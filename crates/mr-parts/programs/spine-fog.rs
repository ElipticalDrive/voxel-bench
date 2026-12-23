//! The spine shaded by face direction, seen through the world's media towards the sky: fog of
//! whatever shape the world describes, by fog along the camera's rays through the same walk.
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
            .field("lighting", 1)
            .field("media", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        let prim = s.node("primary").named("prim");
        let shade = s.node("face_shade").named("shade");
        let seen = s.node("fog").named("seen");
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
        seen.read("colour", shade.out("colour"));
        seen.read("view", view);
        seen.read("sky", world);
        seen.read("lights", world);
        seen.read("media", world);
        seen.read("camera", cam.out("camera"));
        seen.read("query", walk.out("query"));
        s.output(seen.out("colour")).named("image");
    }
}
