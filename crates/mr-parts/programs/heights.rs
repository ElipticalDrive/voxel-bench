//! A heightfield march: one ray per pixel, each stepped column by column over the world's top
//! surface, then the spine's shading. Any camera.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{FaceShade, HeightMarch, PinholeCamera, Primary, TopSurface};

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
        let cam = s.add(PinholeCamera).named("cam");
        let surface = s.add(TopSurface).named("surface");
        let walk = s.add(HeightMarch).named("walk");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        surface.changes(world);
        walk.heightfield(surface.heightfield);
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
