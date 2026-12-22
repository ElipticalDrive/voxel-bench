//! The renderer of `graphs/reference-transparency.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/reference-transparency.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("textures", 1)
        .field("transparency", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_reference").named("cam");
    let cells = s.node("cell_walk").named("cells");
    let rays = s.node("pixel_rays").named("rays");
    let shade = s.node("transparent_reference").named("shade");
    cam.read("view", view);
    cells.read("changes", world);
    rays.read("camera", cam.out("camera"));
    rays.read("query", cells.out("query"));
    rays.read("view", view);
    shade.read("hits", rays.out("hits"));
    shade.read("materials", world);
    shade.read("sky", world);
    shade.read("lights", world);
    shade.read("pictures", world);
    shade.read("camera", cam.out("camera"));
    shade.read("query", cells.out("query"));
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}
