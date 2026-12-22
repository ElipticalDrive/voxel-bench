//! The renderer of `graphs/spine-sunlit-medium.graph`, as a Rust program building its structure.
//!
//! Made from that file, not written by hand; made again (DIR: this file's directory) by
//! `multirenderer program graphs/spine-sunlit-medium.graph DIR`.
use mr_core::structure::Structure;

/// Builds it in `s`.
pub fn program(s: &Structure) {
    let view = s.input("camera data")
        .named("view")
        .field("w", 320)
        .field("h", 200)
        .field("media", 1);
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    let store = s.node("dense_grid").named("store");
    let walk = s.node("dda").named("walk");
    let prim = s.node("primary").named("prim");
    let shade = s.node("shadow_rays").named("shade");
    let seen = s.node("sunlit_medium").named("seen");
    cam.read("view", view);
    store.read("changes", world);
    walk.read("volume", store.out("volume"));
    prim.read("camera", cam.out("camera"));
    prim.read("query", walk.out("query"));
    shade.read("hits", prim.out("hits"));
    shade.read("materials", world);
    shade.read("sky", world);
    shade.read("lights", world);
    shade.read("camera", cam.out("camera"));
    shade.read("query", walk.out("query"));
    prim.read("view", view);
    shade.read("view", view);
    seen.read("colour", shade.out("colour"));
    seen.read("view", view);
    seen.read("sky", world);
    seen.read("lights", world);
    seen.read("media", world);
    seen.read("camera", cam.out("camera"));
    seen.read("query", walk.out("query"));
    s.output(seen.out("colour")).named("image");
}
