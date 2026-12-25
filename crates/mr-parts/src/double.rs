//! Double-f32 arithmetic: a value held as the unevaluated sum `hi + lo` of two f32 ([`Double`]),
//! `|lo|` at most half a step of `hi`, about 48 significant bits; for sums whose terms nearly
//! cancel (a variance as a mean of squared distances), where one f32 loses the result. Written
//! once in Rust and once in WGSL ([`double_wgsl!`]), statement for statement.
//!
//! What it relies on, and what not. The sums are Knuth's two-sum and the normalising fast
//! two-sum: they need each f32 addition and subtraction rounded to the nearest and none of them
//! reordered or folded (`(a + b) - a` kept, not taken as `b`). Rust keeps them; a GPU's driver
//! need not (NVIDIA's, seen on an RTX 5060, folds `(a + b) - a` to `b`, `t - (t - a)` to `a`
//! and takes `b - (s - a)` as `(a + b) - s`: the errors came out 0), so every sum and difference
//! whose result a later step reads passes through [`opaque`] (else a later sum is reordered
//! across it, `x + (y + z)` taken as `(x + y) + z`: a step off in a low part), an identity no
//! compiler sees through (in WGSL the bits through `pack2x16unorm(unpack2x16unorm(..))`, each
//! half `k` read as `k / 65535` and written back rounded: `k` again; the same statements in
//! Rust, where it is nothing). The products need no fused multiply-add (this GPU's is exact,
//! not promised by WGSL) and are not
//! hurt by one: each factor is split by its bits into a high part of 12 significant bits and the
//! rest ([`split`], masking, no product), so each partial product is exact in f32 and a fused
//! `a * b + c` gives the word `a * b` then `+ c` gives; no rounded product ever feeds a sum. The
//! partial products are exact while each pair's exponents add to at least -126 (subnormal
//! results may be flushed by a GPU). Division and the square root are not correctly rounded on
//! every GPU (Vulkan allows 2.5 steps for a quotient): [`quotient`] and [`sqrt`] start from the
//! f32 one and correct it by exact remainders, so their results agree with the Rust ones to
//! about 2^-44 of the value, not bit for bit; the sums and products agree bit for bit.

/// A value `hi + lo`, `hi` the sum rounded to f32 (as the operations here leave it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Double {
    pub hi: f32,
    pub lo: f32,
}

impl Double {
    /// `x` exactly.
    pub fn of(x: f32) -> Double {
        Double { hi: x, lo: 0.0 }
    }
}

/// `x` itself, through a step a compiler cannot see as the identity (in WGSL; nothing in Rust,
/// which reorders no floating-point arithmetic).
#[inline]
pub(crate) fn opaque(x: f32) -> f32 {
    x
}

/// `a + b` exactly, as the rounded sum and its error (Knuth).
#[inline]
pub fn two_sum(a: f32, b: f32) -> Double {
    let s = opaque(a + b);
    let bb = opaque(s - a);
    let av = opaque(s - bb);
    Double { hi: s, lo: opaque(opaque(a - av) + opaque(b - bb)) }
}

/// `a + b` exactly where `|a| >= |b|` or `a` is 0 (Dekker's fast two-sum).
#[inline]
fn fast_two_sum(a: f32, b: f32) -> Double {
    let s = opaque(a + b);
    Double { hi: s, lo: opaque(b - opaque(s - a)) }
}

/// `x` as a high part of at most 12 significant bits (its low 12 bits of significand cleared)
/// and the rest, exactly.
#[inline]
pub fn split(x: f32) -> [f32; 2] {
    let h = f32::from_bits(x.to_bits() & 0xffff_f000);
    [h, x - h]
}

/// `a + b` for an f32 `b`.
#[inline]
pub(crate) fn add_f32(a: Double, b: f32) -> Double {
    let s = two_sum(a.hi, b);
    fast_two_sum(s.hi, opaque(s.lo + a.lo))
}

/// `a + b`.
#[inline]
pub fn add(a: Double, b: Double) -> Double {
    let s = two_sum(a.hi, b.hi);
    let t = two_sum(a.lo, b.lo);
    let u = fast_two_sum(s.hi, opaque(s.lo + t.hi));
    fast_two_sum(u.hi, opaque(u.lo + t.lo))
}

/// `-a`.
#[inline]
pub(crate) fn neg(a: Double) -> Double {
    Double { hi: -a.hi, lo: -a.lo }
}

/// `|a|`.
#[inline]
pub fn abs(a: Double) -> Double {
    if a.hi < 0.0 { neg(a) } else { a }
}

/// `x y` of two f32: the four exact partial products of their [`split`]s, summed.
#[inline]
pub fn product(x: f32, y: f32) -> Double {
    let [xh, xl] = split(x);
    let [yh, yl] = split(y);
    add_f32(add_f32(add_f32(Double::of(xh * yh), xh * yl), xl * yh), xl * yl)
}

/// `a b` (the product of the two low parts, below 2^-48 of it, left out).
#[inline]
pub fn mul(a: Double, b: Double) -> Double {
    add(add(product(a.hi, b.hi), product(a.hi, b.lo)), product(a.lo, b.hi))
}

/// `a / b`, `b` not 0: the f32 quotient corrected twice by the remainder.
#[inline]
pub fn quotient(a: Double, b: Double) -> Double {
    let q0 = a.hi / b.hi;
    let r = add(a, neg(mul(b, Double::of(q0))));
    let q1 = r.hi / b.hi;
    let r = add(r, neg(mul(b, Double::of(q1))));
    add_f32(fast_two_sum(q0, q1), r.hi / b.hi)
}

/// `sqrt(a)`, 0 where `a` is not above 0: the f32 root corrected by one Newton step from the
/// exact remainder.
#[inline]
pub fn sqrt(a: Double) -> Double {
    if a.hi <= 0.0 {
        return Double::default();
    }
    let s = a.hi.sqrt();
    let r = add(a, neg(product(s, s)));
    fast_two_sum(s, r.hi / (2.0 * s))
}

/// `a` rounded to f32.
#[inline]
pub fn narrow(a: Double) -> f32 {
    opaque(a.hi + a.lo)
}

/// The sum of `xs`.
#[inline]
pub fn sum(xs: &[f32]) -> Double {
    let mut s = Double::default();
    for &x in xs {
        s = add_f32(s, x);
    }
    s
}

/// The mean of `xs`, which are not none.
#[inline]
pub fn mean(xs: &[f32]) -> Double {
    quotient(sum(xs), Double::of(xs.len() as f32))
}

/// The mean squared distance of `xs` from `mean` (their variance where `mean` is their mean).
#[inline]
pub fn variance(xs: &[f32], mean: Double) -> Double {
    let mut s = Double::default();
    for &x in xs {
        let d = add_f32(neg(mean), x);
        s = add(s, mul(d, d));
    }
    quotient(s, Double::of(xs.len() as f32))
}

/// The WGSL of this module, statement for statement the Rust: a [`Double`] is a `vec2<f32>`
/// (`x` the high part, `y` the low), `fn $self.df_opaque(x: f32) -> f32`, `fn $self.df_two_sum(a: f32, b: f32) -> vec2<f32>`,
/// `df_fast_two_sum`, `df_split(x: f32) -> vec2<f32>`, `df_add_f32(a: vec2<f32>, b: f32)`,
/// `df_add`, `df_neg`, `df_abs`, `df_product(x: f32, y: f32)`, `df_mul`, `df_quotient`,
/// `df_sqrt`, `df_narrow(a: vec2<f32>) -> f32`; given `$n`, also over a list of `$n` values,
/// `df_sum(xs: array<f32, $n>)`, `df_mean(xs)`, `df_variance(xs, mean: vec2<f32>)`.
macro_rules! double_wgsl {
    () => {
        "
fn $self.df_opaque(x: f32) -> f32 {
    return bitcast<f32>(pack2x16unorm(unpack2x16unorm(bitcast<u32>(x))));
}
fn $self.df_two_sum(a: f32, b: f32) -> vec2<f32> {
    let s = $self.df_opaque(a + b);
    let bb = $self.df_opaque(s - a);
    let av = $self.df_opaque(s - bb);
    return vec2<f32>(s, $self.df_opaque($self.df_opaque(a - av) + $self.df_opaque(b - bb)));
}
fn $self.df_fast_two_sum(a: f32, b: f32) -> vec2<f32> {
    let s = $self.df_opaque(a + b);
    return vec2<f32>(s, $self.df_opaque(b - $self.df_opaque(s - a)));
}
fn $self.df_split(x: f32) -> vec2<f32> {
    let h = bitcast<f32>(bitcast<u32>(x) & 0xfffff000u);
    return vec2<f32>(h, x - h);
}
fn $self.df_add_f32(a: vec2<f32>, b: f32) -> vec2<f32> {
    let s = $self.df_two_sum(a.x, b);
    return $self.df_fast_two_sum(s.x, $self.df_opaque(s.y + a.y));
}
fn $self.df_add(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let s = $self.df_two_sum(a.x, b.x);
    let t = $self.df_two_sum(a.y, b.y);
    let u = $self.df_fast_two_sum(s.x, $self.df_opaque(s.y + t.x));
    return $self.df_fast_two_sum(u.x, $self.df_opaque(u.y + t.y));
}
fn $self.df_neg(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(-a.x, -a.y);
}
fn $self.df_abs(a: vec2<f32>) -> vec2<f32> {
    if a.x < 0.0 {
        return $self.df_neg(a);
    }
    return a;
}
fn $self.df_product(x: f32, y: f32) -> vec2<f32> {
    let xs = $self.df_split(x);
    let ys = $self.df_split(y);
    return $self.df_add_f32($self.df_add_f32($self.df_add_f32(vec2<f32>(xs.x * ys.x, 0.0), xs.x * ys.y), xs.y * ys.x), xs.y * ys.y);
}
fn $self.df_mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return $self.df_add($self.df_add($self.df_product(a.x, b.x), $self.df_product(a.x, b.y)), $self.df_product(a.y, b.x));
}
fn $self.df_quotient(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let q0 = a.x / b.x;
    let r = $self.df_add(a, $self.df_neg($self.df_mul(b, vec2<f32>(q0, 0.0))));
    let q1 = r.x / b.x;
    let r1 = $self.df_add(r, $self.df_neg($self.df_mul(b, vec2<f32>(q1, 0.0))));
    return $self.df_add_f32($self.df_fast_two_sum(q0, q1), r1.x / b.x);
}
fn $self.df_sqrt(a: vec2<f32>) -> vec2<f32> {
    if a.x <= 0.0 {
        return vec2<f32>(0.0);
    }
    let s = sqrt(a.x);
    let r = $self.df_add(a, $self.df_neg($self.df_product(s, s)));
    return $self.df_fast_two_sum(s, r.x / (2.0 * s));
}
fn $self.df_narrow(a: vec2<f32>) -> f32 {
    return $self.df_opaque(a.x + a.y);
}
"
    };
    ($n:literal) => {
        concat!(
            crate::double::double_wgsl!(),
            "fn $self.df_sum(xs: array<f32, ",
            stringify!($n),
            ">) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var i = 0; i < ",
            stringify!($n),
            "; i++) {
        s = $self.df_add_f32(s, xs[i]);
    }
    return s;
}
fn $self.df_mean(xs: array<f32, ",
            stringify!($n),
            ">) -> vec2<f32> {
    return $self.df_quotient($self.df_sum(xs), vec2<f32>(",
            stringify!($n),
            ".0, 0.0));
}
fn $self.df_variance(xs: array<f32, ",
            stringify!($n),
            ">, mean: vec2<f32>) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var i = 0; i < ",
            stringify!($n),
            "; i++) {
        let d = $self.df_add_f32($self.df_neg(mean), xs[i]);
        s = $self.df_add(s, $self.df_mul(d, d));
    }
    return $self.df_quotient(s, vec2<f32>(",
            stringify!($n),
            ".0, 0.0));
}
"
        )
    };
}
pub(crate) use double_wgsl;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Values spread over magnitudes, signs and nearly equal neighbours (the cancelling ones).
    pub(crate) fn spread() -> Vec<f32> {
        let mut s = 0x9e37_79b9_u32;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        let mut v = vec![];
        for k in 0..4000 {
            let r = next();
            let x = (r >> 8) as f32 / (1 << 24) as f32 * 2f32.powi((k % 40) - 20);
            let x = if r & 1 == 1 { -x } else { x };
            v.push(x);
            if k % 3 == 0 {
                v.push(f32::from_bits(x.to_bits() + 1 + (r >> 29)));
            }
        }
        v.extend([0.0, 1.0, -1.0, 1.0 + f32::EPSILON, 3.0, 0.1, 1e-6, 1e6]);
        v
    }

    fn value(d: Double) -> f64 {
        f64::from(d.hi) + f64::from(d.lo)
    }

    /// Within `bits` relative bits of `want` (or of `scale` where that is larger).
    fn near(got: Double, want: f64, scale: f64, bits: i32, what: &str) {
        let e = (value(got) - want).abs();
        assert!(e <= want.abs().max(scale) * 2f64.powi(-bits), "{what}: {got:?} = {} against {want}", value(got));
    }

    /// The two-sum and the product are exact, against f64; the sum of two doubles, the product,
    /// the quotient and the root are within 2^-44 of the value.
    #[test]
    fn the_operations_against_f64() {
        let v = spread();
        for w in v.windows(2) {
            let (a, b) = (w[0], w[1]);
            let s = two_sum(a, b);
            assert_eq!(value(s), f64::from(a) + f64::from(b), "two_sum {a} {b}");
            assert_eq!(s.hi, a + b);
            let p = product(a, b);
            assert_eq!(value(p), f64::from(a) * f64::from(b), "product {a} {b}");
            assert_eq!(narrow(p), a * b, "narrowed product {a} {b}");
            let (x, y) = (two_sum(a, b * 1e-9), product(b, a + 0.5));
            near(add(x, y), value(x) + value(y), value(x).abs().max(value(y).abs()), 46, "add");
            near(mul(x, y), value(x) * value(y), 0.0, 45, "mul");
            if value(y) != 0.0 {
                near(quotient(x, y), value(x) / value(y), 0.0, 45, "quotient");
            }
            near(sqrt(abs(x)), value(abs(x)).sqrt(), 0.0, 45, "sqrt");
        }
    }

    /// Over 9 values nearly equal (a bright flat neighbourhood with a step of noise), the mean
    /// is that of f64 to about 2^-46 and the variance well within an f32 step (2^-26), where the single-f32 `E[x^2] - mean^2`
    /// is wrong in its leading digits.
    #[test]
    fn mean_and_variance_of_nearly_equal_values() {
        let v = spread();
        let mut worst_f32 = 0.0_f64;
        for (k, w) in v.as_chunks::<9>().0.iter().enumerate() {
            let base = 1.0 + (k % 7) as f32;
            let xs: Vec<f32> = w.iter().map(|x| base + x.abs().min(1.0) * 2f32.powi(-12 - (k % 9) as i32)).collect();
            let m64 = xs.iter().map(|&x| f64::from(x)).sum::<f64>() / 9.0;
            let v64 = xs.iter().map(|&x| (f64::from(x) - m64).powi(2)).sum::<f64>() / 9.0;
            let m = mean(&xs);
            near(m, m64, 0.0, 46, "mean");
            assert_eq!(value(sum(&xs)), xs.iter().map(|&x| f64::from(x)).sum::<f64>(), "sum");
            let var = variance(&xs, m);
            near(var, v64, 0.0, 26, "variance");
            near(sqrt(var), v64.sqrt(), 0.0, 27, "deviation");
            let (s, q) = (xs.iter().sum::<f32>() / 9.0, xs.iter().map(|x| x * x).sum::<f32>() / 9.0);
            if v64 > 0.0 {
                worst_f32 = worst_f32.max((f64::from(q - s * s) - v64).abs() / v64);
            }
        }
        assert!(worst_f32 > 1.0, "single f32 loses the variance: {worst_f32}");
    }
}
