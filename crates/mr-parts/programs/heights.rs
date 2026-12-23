//! A heightfield march: one ray per pixel, each stepped column by column over the world's top
//! surface, then the spine's shading. Any camera. Its reference: columns-reference.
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
            .field("ty", 20)
            .field("shift", -0.8)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let surface = s.node("top_surface").named("surface");
        let walk = s.node("height_march").named("walk");
        let prim = s.node("primary").named("prim");
        let shade = s.node("face_shade").named("shade");
        cam.read("view", view);
        surface.read("changes", world);
        walk.read("heightfield", surface.out("heightfield"));
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        prim.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
