//! Folding ([`super::fold`]) of a planted shader holding each form: a branch on a baked
//! constant, loops of no trips (the counter from its declaration, and stored just before the
//! loop inside another), integer and boolean identities, a choice on a constant, a statement
//! after a return; and float forms that must stay (`f * 0.0`, `f + 0.0` of any `f`). The folded
//! module is written back as text and printed; on this machine's GPU (where one opens) it gives
//! the words of the module as made, over values making those float forms differ from their
//! folds (negative zero, infinities, NaNs, a subnormal).
use naga::valid::{Capabilities, ValidationFlags, Validator};

use super::fold::folded;
use super::gpu::{Binding, Gpu, Groups, Held};

/// Words written per value.
const OUT: usize = 8;

const SHADER: &str = "
@group(0) @binding(0) var<storage, read> ins: array<u32>;
@group(0) @binding(1) var<storage, read_write> out: array<u32>;
const N: u32 = 64u;

fn worked(x: u32) -> u32 {
    return x * 3u + 1u;
}

@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= N {
        return;
    }
    let x = ins[i];
    let o = i * 8u;
    let strength = f32((0.0));
    if strength == 0.0 {
        out[o] = x;
    } else {
        out[o] = worked(x);
    }
    for (var k = 0u; k < u32((0.0)); k++) {
        out[o] += worked(k);
    }
    out[o + 1u] = 0u;
    for (var a = 0u; a < 2u; a++) {
        for (var b = 4u; b < 4u; b++) {
            out[o + 1u] += worked(b);
        }
        out[o + 1u] += a;
    }
    out[o + 2u] = 0u;
    var c = 0u;
    c = x % 3u;
    for (; c < 2u; c++) {
        out[o + 2u] += 1u;
    }
    out[o + 3u] = (((x + 0u) * 1u) | 0u) ^ 0u;
    out[o + 4u] = x * 0u + (x & 0u);
    out[o + 5u] = select(u32((x > 3u) & true | false), x, 1 > 2) << 0u;
    let f = bitcast<f32>(x);
    out[o + 6u] = bitcast<u32>(f * 0.0);
    out[o + 7u] = bitcast<u32>(f + 0.0);
    return;
    out[o] = worked(x);
}
";

/// The values given: integers about the branches, and floats' words where folding a float form
/// would change a bit.
fn values() -> Vec<u32> {
    let special = [0x8000_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0xffc0_0001, 0x0000_0001, 0x8000_0001];
    let mut v: Vec<u32> = (0..32).chain(special).collect();
    v.extend((0..64 - v.len() as u32).map(|k| k.wrapping_mul(2_654_435_761).rotate_left(k)));
    v
}

/// The float binary operations of the module's entry point.
fn float_operations(m: &naga::Module) -> usize {
    let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(m).unwrap();
    let float = |h: naga::Handle<naga::Expression>| {
        info.get_entry_point(0)[h].ty.inner_with(&m.types).scalar_kind() == Some(naga::ScalarKind::Float)
    };
    let f = &m.entry_points[0].function;
    f.expressions.iter().filter(|&(h, e)| matches!(e, naga::Expression::Binary { .. }) && float(h)).count()
}

#[test]
fn each_form_is_folded_and_the_float_forms_are_left() {
    let made = naga::front::wgsl::parse_str(SHADER).unwrap();
    let (module, removed) = folded(SHADER).unwrap_or_else(|e| panic!("{e}"));
    let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
    let text = naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty()).unwrap();
    println!("{removed:?}\n{text}");
    assert_eq!((removed.branches, removed.loops), (1, 2), "the branch on the baked strength, two loops");
    assert!(removed.operations >= 9, "{removed:?}");
    assert_eq!(removed.functions, 1, "`worked` is no longer called");
    assert!(!text.contains("worked") && !text.contains("strength"), "{text}");
    assert!(!text.contains("+ 0u") && !text.contains("* 1u") && !text.contains("* 0u") && !text.contains("<< 0u"));
    assert!(text.contains("= u32(x);"), "x + 0, * 1, | 0, ^ 0: x as itself");
    assert_eq!(float_operations(&module), 2, "f * 0.0 and f + 0.0 stay");
    assert_eq!(float_operations(&made), 2);
    // The loop whose counter is written before it stays: one loop (of three) and the outer one.
    assert_eq!(text.matches("loop {").count(), 2, "{text}");
}

#[test]
fn the_folded_shader_gives_the_words_of_the_shader_as_made() {
    let gpu = match Gpu::get(super::gpu::FIRST) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("SKIPPED: {e}");
            return;
        }
    };
    let xs = values();
    let ins = gpu.upload(&xs);
    let binds = [Binding::Read, Binding::Write];
    let run = |fold: bool| {
        let p = gpu.pipeline_folded(SHADER, &binds, fold).expect("the shader builds");
        let out = Held::new(&gpu, gpu.output(OUT * xs.len()), OUT * xs.len());
        gpu.dispatch(&p, &[&ins, &out.buf], &[None, None], Groups::Fixed([1, 1]));
        let mut words = [vec![]];
        gpu.read(&[(&out, OUT * xs.len())], &mut words, None);
        words[0].clone()
    };
    let (made, folded) = (run(false), run(true));
    for (i, &x) in xs.iter().enumerate() {
        let want = [x, 1, [2, 1, 0][(x % 3) as usize], x, 0, u32::from(x > 3)];
        assert_eq!(&made[OUT * i..OUT * i + 6], want, "as made, x = {x:#x}");
        assert_eq!(folded[OUT * i..OUT * (i + 1)], made[OUT * i..OUT * (i + 1)], "x = {x:#x}");
    }
}
