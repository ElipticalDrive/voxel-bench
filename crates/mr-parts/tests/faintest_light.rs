//! How faint a light still counts, the view's knob `faintest_light`: under one point light whose
//! strength falls below the threshold within the picture, a surface and a medium shade alike on
//! the CPU and the GPU, darker beyond where it stops counting and the same before; and a change
//! of the knob leaves stale the nodes lit by the world's lights alone.
use mr_core::{Options, Program};
use mr_testing::{compiled, structure, all_on_gpu, set_field};

const SIZE: [u32; 2] = [64, 40];

/// The world's lights, as the input node of the world's member.
const LIGHTS: &str = "world.lighting.lights";

/// The program of `name` looking down on the tests' world, whose lights count down to `stops` below white, on the GPU where `gpu`;
/// `None` where its device does not open.
fn program(name: &str, stops: u32, gpu: bool) -> Option<Program> {
    let mut g = structure(name);
    let eye = [("x", 16.0), ("y", 14.0), ("z", -4.0), ("tx", 16.0), ("ty", 0.0), ("tz", 14.0)];
    for (field, value) in eye.into_iter().chain([("faintest_light", f64::from(stops))]) {
        set_field(&mut g, "view", field, Some(value));
    }
    if gpu {
        all_on_gpu(&mut g);
    }
    let options = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    compiled(&g, &mr_parts::library(), options).map(|p| p.unwrap_or_else(|e| panic!("{name}: {e:?}")))
}

/// The channels of the picture of `p` under a point light of strength 2 at (10, 4, 9), low over
/// the floor of the tests' world: at 2^-6 it counts up to sqrt(128) from it.
fn picture(p: Program) -> Vec<f32> {
    let mut fed = mr_parts::Fed::with(p, mr_testing::tests_world()).unwrap_or_else(|e| panic!("{e}"));
    mr_parts::set_size(&mut fed, SIZE).unwrap();
    fed.feeder.feed(&mut fed.program).unwrap_or_else(|e| panic!("{e}"));
    let light: [f32; 13] = [10.0, 4.0, 9.0, 2.0, 2.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let words = std::iter::once(0).chain(light.map(f32::to_bits)).collect();
    let element = fed.program.input_element(LIGHTS).unwrap_or_else(|e| panic!("{e}: {:?}", fed.program.inputs())).clone();
    fed.program.set_input(LIGHTS, &element, words).unwrap_or_else(|e| panic!("{e}"));
    let out = fed.program.next_values().unwrap_or_else(|e| panic!("{e}"));
    let image = out.into_iter().find(|o| o.name == "image").expect("an output image");
    image.words.iter().map(|w| f32::from_bits(*w)).collect()
}

/// `name` with every light counted (24 stops) and down to 6 stops, on the CPU and on the GPU.
fn crossed(name: &str) {
    let all = picture(program(name, 24, false).expect("the CPU"));
    let near = picture(program(name, 6, false).expect("the CPU"));
    let darker = near.iter().zip(&all).filter(|(n, a)| n < a).count();
    let same = near.iter().zip(&all).filter(|(n, a)| n == a).count();
    eprintln!("{name}: of {} channels {darker} darker at 6 stops, {same} the same", all.len());
    assert_eq!(darker + same, all.len(), "{name}: brighter with a light left out");
    assert!(darker > 100 && same > 100, "{name}: the threshold does not cross the picture");
    let Some(p) = program(name, 6, true) else { return };
    // Absolute: a colour the fog leaves nearly nothing of (1e-40) is 0 on the GPU. Far below what
    // a light at the threshold adds, 2^-6 of a colour.
    let most = near.iter().zip(&picture(p)).map(|(c, g)| (c - g).abs()).fold(0.0, f32::max);
    eprintln!("{name}: the GPU within {most:e} of the CPU");
    assert!(most < 0.5f32.powi(17), "{name}: the GPU {most:e} off the CPU");
}

#[test]
fn a_surface_leaves_out_a_faint_light_alike_on_cpu_and_gpu() {
    crossed("spine-sunlit");
}

#[test]
fn a_medium_leaves_out_a_faint_light_alike_on_cpu_and_gpu() {
    crossed("spine-sunlit-medium");
}

#[test]
fn a_change_of_the_knob_leaves_stale_the_nodes_lit_by_the_lights_alone() {
    for (name, lit) in [("spine-sunlit-medium", vec!["shade", "shafts"]), ("spine", vec![])] {
        let p = program(name, 16, false).expect("the CPU");
        assert_eq!(p.incomplete("faintest_light", 8.0), lit, "{name}");
        assert!(p.incomplete("faintest_light", 16.0).is_empty(), "{name}");
    }
}
