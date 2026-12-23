//! The spine with height fog over its shaded colours (rendering: it reads the world's lights):
//! its colours seen through fog thinning with height along the primary hits' rays, by height_fog
//! ahead of the output node.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        let prim = s.node("primary").named("prim");
        let shade = s.node("face_shade").named("shade");
        let post = s.node("height_fog").named("post");
        cam.read("view", view);
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        prim.read("view", view);
        shade.read("view", view);
        post.read("colour", shade.out("colour"));
        post.read("hits", prim.out("hits"));
        post.read("lights", world);
        post.read("view", view);
        s.output(post.out("fogged")).named("image");
    }
}
