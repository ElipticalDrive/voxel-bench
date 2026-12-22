//! The renderer of `graphs/reference-height-fog.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/reference-height-fog.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("lighting", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_reference").named("cam");
    let cells = s.node("cell_walk").named("cells");
    let rays = s.node("pixel_rays").named("rays");
    let shade = s.node("material_shade").named("shade");
    let post = s.node("height_fog_reference").named("post");
    cam.read("view", view);
    cells.read("changes", world);
    rays.read("camera", cam.out("camera"));
    rays.read("query", cells.out("query"));
    rays.read("view", view);
    shade.read("hits", rays.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    shade.read("view", view);
    post.read("colour", shade.out("colour"));
    post.read("hits", rays.out("hits"));
    post.read("lights", world);
    post.read("view", view);
    s.output(post.out("fogged")).named("image");
}
