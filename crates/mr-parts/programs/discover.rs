//! The renderer of `graphs/discover.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/discover.graph DIR`.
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
    let store = s.node("dense_grid").named("store");
    let walk = s.node("dda").named("walk");
    let seed = s.node("screen_tiles").named("seed");
    let disc = s.node("quadtree_discover").named("disc");
    let shade = s.node("face_shade").named("shade");
    cam.read("view", view);
    store.read("changes", world);
    walk.read("volume", store.out("volume"));
    disc.read("volume", store.out("volume"));
    disc.read("camera", cam.out("camera"));
    disc.read("query", walk.out("query"));
    disc.read("tiles", seed.out("tiles"));
    disc.read("tiles", disc.out("children")).iterated();
    shade.read("hits", disc.out("hits"));
    shade.read("materials", world);
    shade.read("lights", world);
    seed.read("view", view);
    disc.read("view", view);
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}
