//! The renderer of `graphs/columns-reference.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/columns-reference.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("ty", 20)
        .field("shift", -0.8)
        .field("lighting", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    let surface = s.node("top_surface").named("surface");
    let walk = s.node("brute_walk").named("walk");
    let prim = s.node("primary").named("prim");
    let shade = s.node("face_shade").named("shade");
    cam.read("view", view);
    surface.read("changes", world);
    walk.read("volume", surface.out("filled"));
    prim.read("camera", cam.out("camera"));
    prim.read("query", walk.out("query"));
    shade.read("hits", prim.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    prim.read("view", view);
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}
