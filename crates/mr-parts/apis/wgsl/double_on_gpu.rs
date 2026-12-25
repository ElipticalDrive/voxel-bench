//! The double-f32 WGSL ([`crate::double::double_wgsl`]) on this machine's GPU against the Rust
//! ([`crate::double`]) over a spread of values, the cancelling ones among them: the two-sum,
//! the product, the sum of two, the product of two and the sum of a list give the same words
//! (`hi` and `lo`); the quotient, the root and the mean, which start from the GPU's own
//! division and root (not correctly rounded everywhere), agree to about 2^-44 of the value, the
//! variance (of distances from those means) to 2^-26. The test's own rounded product
//! `b * 1e-9` passes through the opaque step, as a driver may fuse it into the sum after it.
//! Also says whether this GPU's `fma` is exact (not relied on: the helpers use none).
use super::gpu::{Binding, Gpu, Groups, Held};
use crate::double::{self, Double};

/// The words written per pair (and per list of nine).
const OUT: usize = 20;

const SHADER: &str = concat!(
    "
@group(0) @binding(0) var<storage, read> pairs: array<f32>;
@group(0) @binding(1) var<storage, read> lists: array<f32>;
@group(0) @binding(2) var<storage, read_write> out: array<f32>;
",
    crate::double::double_wgsl!(9),
    "
fn put(i: u32, k: u32, d: vec2<f32>) {
    out[20u * i + k] = d.x;
    out[20u * i + k + 1u] = d.y;
}
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if 2u * i + 1u >= arrayLength(&pairs) { return; }
    let a = pairs[2u * i];
    let b = pairs[2u * i + 1u];
    put(i, 0u, $self.df_two_sum(a, b));
    put(i, 2u, $self.df_product(a, b));
    let x = $self.df_two_sum(a, $self.df_opaque(b * 1e-9));
    let y = $self.df_product(b, a + 0.5);
    put(i, 4u, $self.df_add(x, y));
    put(i, 6u, $self.df_mul(x, y));
    put(i, 8u, $self.df_quotient(x, y));
    put(i, 10u, $self.df_sqrt($self.df_abs(x)));
    var xs: array<f32, 9>;
    for (var k = 0u; k < 9u; k++) {
        xs[k] = lists[(9u * i + k) % arrayLength(&lists)];
    }
    put(i, 12u, $self.df_sum(xs));
    let m = $self.df_mean(xs);
    put(i, 14u, m);
    put(i, 16u, $self.df_variance(xs, m));
    out[20u * i + 18u] = fma(a, b, -(a * b));
    out[20u * i + 19u] = $self.df_narrow($self.df_product(a, b));
}
"
);

fn value(d: Double) -> f64 {
    f64::from(d.hi) + f64::from(d.lo)
}

#[test]
fn the_wgsl_gives_the_rust_words() {
    let gpu = match Gpu::get(super::gpu::FIRST) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("SKIPPED: {e}");
            return;
        }
    };
    let pairs = double::tests::spread();
    let pairs = &pairs[..pairs.len() / 2 * 2];
    let lists: Vec<f32> = pairs.iter().enumerate().map(|(k, x)| 1.0 + (k % 5) as f32 + x.abs().min(1.0) * 2f32.powi(-14)).collect();
    let n = pairs.len() / 2;
    let src = SHADER.replace("$self.", "t_");
    let p = gpu.pipeline(&src, &[Binding::Read, Binding::Read, Binding::Write]).expect("the shader builds");
    let ins = gpu.upload(&pairs.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
    let ls = gpu.upload(&lists.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
    let out = Held::new(&gpu, gpu.output(OUT * n), OUT * n);
    gpu.dispatch(&p, &[&ins, &ls, &out.buf], &[None, None, None], Groups::Fixed([(n as u32).div_ceil(64), 1]));
    let mut words = [vec![]];
    gpu.read(&[(&out, OUT * n)], &mut words, None);
    let got: Vec<f32> = words[0].iter().map(|&w| f32::from_bits(w)).collect();
    let at = |i: usize, k: usize| Double { hi: got[OUT * i + k], lo: got[OUT * i + k + 1] };
    let same = |g: Double, w: Double, what: &str, a: f32, b: f32| {
        assert_eq!((g.hi.to_bits(), g.lo.to_bits()), (w.hi.to_bits(), w.lo.to_bits()), "{what} of {a:e} {b:e}: GPU {g:?} Rust {w:?}");
    };
    let near = |g: Double, w: Double, what: &str, a: f32, b: f32| {
        let e = (value(g) - value(w)).abs();
        assert!(e <= value(w).abs() * 2f64.powi(-44), "{what} of {a:e} {b:e}: GPU {g:?} Rust {w:?}");
    };
    let mut fma_inexact = 0;
    for i in 0..n {
        let (a, b) = (pairs[2 * i], pairs[2 * i + 1]);
        same(at(i, 0), double::two_sum(a, b), "two_sum", a, b);
        same(at(i, 2), double::product(a, b), "product", a, b);
        let (x, y) = (double::two_sum(a, b * 1e-9), double::product(b, a + 0.5));
        same(at(i, 4), double::add(x, y), "add", a, b);
        same(at(i, 6), double::mul(x, y), "mul", a, b);
        if y.hi != 0.0 {
            near(at(i, 8), double::quotient(x, y), "quotient", a, b);
        }
        near(at(i, 10), double::sqrt(double::abs(x)), "sqrt", a, b);
        let xs: Vec<f32> = (0..9).map(|k| lists[(9 * i + k) % lists.len()]).collect();
        same(at(i, 12), double::sum(&xs), "sum", a, b);
        let m = double::mean(&xs);
        near(at(i, 14), m, "mean", a, b);
        let v = double::variance(&xs, m);
        let e = (value(at(i, 16)) - value(v)).abs();
        assert!(e <= value(v).abs() * 2f64.powi(-26) + 2f64.powi(-80), "variance of list {i}: GPU {:?} Rust {v:?}", at(i, 16));
        assert_eq!(got[OUT * i + 19], double::narrow(double::product(a, b)), "narrowed product {a:e} {b:e}");
        let err = f64::from(a) * f64::from(b) - f64::from(a * b);
        if f64::from(got[OUT * i + 18]) != err && (err as f32) as f64 == err {
            fma_inexact += 1;
        }
    }
    println!("{n} pairs on {}: fma inexact in {fma_inexact}", gpu.name);
}

