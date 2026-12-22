//! The renderer of `graphs/blocks.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/blocks.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("lighting", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    let boxes = s.node("box_list").named("boxes");
    let bvh = s.node("box_bvh_query").named("bvh");
    let prim = s.node("primary").named("prim");
    let shade = s.node("face_shade").named("shade");
    cam.read("view", view);
    boxes.read("changes", world);
    bvh.read("blocks", boxes.out("blocks"));
    prim.read("query", bvh.out("query"));
    prim.read("camera", cam.out("camera"));
    shade.read("hits", prim.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    prim.read("view", view);
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}
