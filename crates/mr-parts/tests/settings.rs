//! A knob's value as code reads it: a value between a knob's steps reads as its nearest step, on
//! every API a component has code in, compiled and set live alike (the one rounding of the core,
//! [`mr_core::KnobDecl::rounded`]).
use mr_core::{InputElement, Program};
use mr_testing::{built, unopened};

/// The radial blur's output words with its knob `strength` compiled at `compiled`, then set live
/// to each of `live` (the words after each), its node in API `api`; none where the device does
/// not open.
fn blurred(api: &str, native: bool, compiled: f64, live: &[f64]) -> Option<Vec<Vec<u32>>> {
    let g = built(|s| {
        let view = s.input("camera data").named("view");
        let colours = s.input("field of colours").named("colours");
        let mut blur = s.node("radial_blur").named("blur").api(api).knob("strength", compiled);
        if !native {
            blur = blur.within(s.unit(&["gpu"]).named("gpu"));
        }
        blur.read("colour", colours);
        blur.read("view", view);
        s.output(blur.out("blurred")).named("o");
    });
    let mut p = match Program::compile(&g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{g}"),
    };
    mr_parts::set_size(&mut p, [16, 12]).unwrap();
    // Colours of every pixel, each channel another value in [0, 2).
    let colours = (0..16 * 12 * 3).map(|i: u32| ((i * 37 % 101) as f32 / 50.0).to_bits()).collect();
    p.set_input("colours", &InputElement::of("field of colours", &[]), colours).unwrap();
    let words = |p: &mut Program| p.next_stored().unwrap().into_iter().find(|o| o.0 == "o").expect("o").1.to_vec();
    let mut out = vec![words(&mut p)];
    for &v in live {
        p.set_knob("blur", "strength", v).unwrap();
        out.push(words(&mut p));
    }
    Some(out)
}

/// On every API of the radial blur, `strength` (steps of 1/256) at 0.25 + 0.4/256 reads as 0.25:
/// compiled so it gives the words of 0.25 compiled, and set live from 0.5 (other words) to
/// 0.5 + 0.3/256 and then to 0.25 + 0.4/256 it gives those of 0.5 and of 0.25 again.
#[test]
fn a_value_between_steps_reads_as_its_nearest_step_on_every_api_compiled_and_live() {
    let lib = mr_parts::library();
    let step = 1.0 / 256.0;
    let (low, high) = (0.25, 0.5);
    let mut ran = vec![];
    for (api, _) in &lib.component("radial_blur").expect("the radial blur").code {
        let native = lib.apis().iter().find(|(a, _)| a == api).expect("a known API").1.facts.native;
        let Some(at_low) = blurred(api, native, low, &[]) else { continue };
        let between = blurred(api, native, low + 0.4 * step, &[]).unwrap();
        assert_eq!(between, at_low, "{api}: compiled between steps");
        let live = blurred(api, native, high, &[high + 0.3 * step, low + 0.4 * step]).unwrap();
        assert_ne!(live[0], at_low[0], "{api}: the two steps give other words");
        assert_eq!([&live[1], &live[2]], [&live[0], &at_low[0]], "{api}: set live between steps");
        ran.push(*api);
    }
    assert!(ran.contains(&"scalar"), "{ran:?}");
}
