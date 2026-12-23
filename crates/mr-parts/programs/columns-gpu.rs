//! The column march on the GPU: the top surface kept on the CPU, its heightfield compiled into
//! the march, marched once per screen column, then shaded there. Its reference:
//! columns-reference.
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
        let march = s.node("column_march").named("march").within(gpu);
        let shade = s.node("face_shade").named("shade").within(gpu);
        cam.read("view", view);
        surface.read("changes", world);
        march.read("camera", cam.out("camera"));
        march.read("heightfield", surface.out("heightfield"));
        shade.read("hits", march.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        march.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
