//! The renderer of `graphs/textured-reference.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/textured-reference.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("lighting", 1)
        .field("textures", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_reference").named("cam");
    let cells = s.node("cell_walk").named("cells");
    let rays = s.node("pixel_rays").named("rays");
    let shade = s.node("material_shade").named("shade");
    cam.read("view", view);
    cells.read("changes", world);
    rays.read("camera", cam.out("camera"));
    rays.read("query", cells.out("query"));
    rays.read("view", view);
    shade.read("hits", rays.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    shade.read("view", view);
    shade.read("pictures", world);
    s.output(shade.out("colour")).named("image");
}
