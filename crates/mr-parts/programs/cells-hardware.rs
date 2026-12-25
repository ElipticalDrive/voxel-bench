//! Ray queries answered by the GPU's ray-query hardware: one box per non-empty cell in an
//! acceleration structure, each box met exactly.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{FaceShade, HardwareCellQuery, PinholeCamera, Primary};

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
        let cam = s.add(PinholeCamera).named("cam");
        let cells = s.add(HardwareCellQuery).named("cells");
        let prim = s.add(Primary).named("prim").within(gpu);
        let shade = s.add(FaceShade).named("shade").within(gpu);
        cam.view(view);
        cells.changes(world);
        prim.query(cells.query);
        prim.camera(cam.camera);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
