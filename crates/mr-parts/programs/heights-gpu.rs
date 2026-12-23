//! The heightfield march on the GPU: the march compiled into the per-pixel query there, over
//! the top surface's heightfield as words. Its reference: columns-reference.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let gpu = s.unit(&["gpu"]).named("gpu");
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
        let walk = s.node("height_march").named("walk").within(gpu);
        let prim = s.node("primary").named("prim").within(gpu);
        let shade = s.node("face_shade").named("shade").within(gpu);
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
