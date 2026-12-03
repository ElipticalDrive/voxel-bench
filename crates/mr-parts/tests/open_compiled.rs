//! Open functions compiled into native callers: a native caller of another node's open
//! functions (primary rays calling a camera and a walk, the walk calling a voxel volume) built
//! with them in place calls none of them through its value's dynamic form, where the dynamic
//! form of the same graph makes such calls per pixel and per step, and both give one image.
use std::fs;

use mr_core::{Builds, Graph, Options, Program};
use mr_parts::{Fed, image::Image, indirect};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [64, 40];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// The image of the third frame of `g` (the world arrives on the first; the third runs after
/// any frame that checks a build), and the calls made through dynamic forms in it.
fn counted(g: &Graph, options: Options) -> (Image, u64) {
    let mut p = Program::compile_with(g, &mr_parts::library(), options)
        .map(Fed::new)
        .unwrap_or_else(|e| panic!("{e:?}"));
    mr_parts::set_size(&mut p, SCREEN).unwrap();
    p.frame().unwrap();
    p.frame().unwrap();
    indirect::counting(true);
    let out = p.frame().unwrap();
    let calls = indirect::calls();
    indirect::counting(false);
    let images = mr_parts::images(&out, Some(SCREEN));
    (images.into_iter().find(|(n, _)| n == "image").unwrap().1, calls)
}

#[test]
fn native_callers_make_no_indirect_call_of_open_functions_compiled_in() {
    let _keep = mr_core::Keep::new();
    let pixels = (SCREEN[0] * SCREEN[1]) as u64;
    for name in ["spine.graph", "spine-reference.graph"] {
        let g = graph(name);
        let (dynamic, through) = counted(&g, Options { fuse: false, ..Options::default() });
        let built = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
        let (compiled, left) = counted(&g, built);
        eprintln!("{name}: {through} calls through dynamic forms unfused, {left} built ({pixels} px)");
        // Each pixel calls the camera and the walk through their values at least.
        assert!(through >= 2 * pixels, "{name}: the count sees the dynamic form ({through})");
        assert_eq!(left, 0, "{name}: calls through dynamic forms in the built form");
        assert!(dynamic == compiled, "{name}: the built form gives the dynamic form's image");
    }
}
