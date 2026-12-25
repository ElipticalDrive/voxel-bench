//! The volume the top surface fills, read on the GPU by a walk compiled there (next to the
//! heightfield in the same node's code).
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, FaceShade, PinholeCamera, Primary, TopSurface};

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
        let cam = s.add(PinholeCamera).named("cam");
        let surface = s.add(TopSurface).named("surface");
        let walk = s.add(Dda).named("walk").within(gpu);
        let prim = s.add(Primary).named("prim").within(gpu);
        let shade = s.add(FaceShade).named("shade").within(gpu);
        cam.view(view);
        surface.changes(world);
        walk.volume(surface.filled);
        prim.camera(cam.camera);
        prim.query(walk.query);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
