//! The yardsticks make the spine graph's pixels: the CPU loop those of the spine run on the CPU,
//! the shader those of the spine run all on the GPU, for two world sizes and two screens.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};
use mr_yardsticks::{GpuSpine, Grid, Pose, cpu_frame, image};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const TMAX: f32 = 1000.0;

/// The graph's image on its second frame, with the world of floor edge `size`.
fn graph_image(name: &str, size: i32, screen: Screen) -> Image {
    let g = Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap();
    let mut p = Program::compile(&g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}"));
    p.set_knob("world", "size", size as f64).unwrap();
    p.frame(screen).unwrap();
    p.frame(screen).unwrap()
        .into_iter()
        .find(|(n, _)| n == "image")
        .unwrap()
        .1
}

const CASES: [(i32, Screen); 2] = [
    (32, Screen { w: 160, h: 100 }),
    (77, Screen { w: 123, h: 61 }),
];

#[test]
fn cpu_loop_makes_the_spines_pixels() {
    for (size, screen) in CASES {
        let mut colours = vec![];
        cpu_frame(
            &Grid::world(size),
            Pose::default(),
            screen,
            TMAX,
            &mut colours,
        );
        let share = image(screen, &colours).matching(&graph_image("spine.graph", size, screen));
        assert_eq!(share, 1.0, "size {size}: {:.3} % equal", 100.0 * share);
    }
}

#[test]
fn shader_makes_the_spines_pixels() {
    for (size, screen) in CASES {
        let spine = match GpuSpine::new(&Grid::world(size), Pose::default(), screen, TMAX) {
            Ok(s) => s,
            Err(e) => return eprintln!("skipped: {e}"),
        };
        let mut colours = vec![];
        spine.frame(&mut colours);
        let share =
            image(screen, &colours).matching(&graph_image("spine-all-gpu.graph", size, screen));
        assert_eq!(share, 1.0, "size {size}: {:.3} % equal", 100.0 * share);
    }
}
