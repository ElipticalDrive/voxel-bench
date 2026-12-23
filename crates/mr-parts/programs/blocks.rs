//! The world's solid cells merged into blocks, asked through a bounding volume hierarchy over
//! them. Its reference: spine-reference.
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
}
