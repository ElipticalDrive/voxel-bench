//! Quadtree discovery on the GPU: the rounds of the discoverer run there, each round's count
//! read back at its end. Its reference is the spine's.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let g = s.unit(&["gpu"]).named("g");
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store").within(g);
        let walk = s.node("dda").named("walk").within(g);
        let seed = s.node("screen_tiles").named("seed");
        let disc = s.node("quadtree_discover").named("disc").within(g);
        let shade = s.node("face_shade").named("shade").within(g);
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
}
