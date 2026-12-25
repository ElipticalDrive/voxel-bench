//! A column march: the world's top surface as a heightfield, marched once per screen column,
//! then the spine's shading. The camera is level, looking down by lens shift (exact).
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{ColumnMarch, FaceShade, PinholeCamera, TopSurface};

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
        let march = s.add(ColumnMarch).named("march");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        surface.changes(world);
        march.camera(cam.camera);
        march.heightfield(surface.heightfield);
        shade.hits(march.hits);
        shade.materials(world);
        shade.sky(world);
        march.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
