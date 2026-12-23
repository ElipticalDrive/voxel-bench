//! Ray queries answered by the GPU's ray-query hardware: one box per non-empty cell in an
//! acceleration structure, each box met exactly. Its reference: spine-reference.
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
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let cells = s.node("hardware_cell_query").named("cells");
        let prim = s.node("primary").named("prim").within(gpu);
        let shade = s.node("face_shade").named("shade").within(gpu);
        cam.read("view", view);
        cells.read("changes", world);
        prim.read("query", cells.out("query"));
        prim.read("camera", cam.out("camera"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        prim.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
