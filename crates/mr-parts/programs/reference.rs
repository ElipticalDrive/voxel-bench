//! The reference components as a renderer of their own: reference components only (the camera, the
//! cells kept from the world's changes and each ray met with the nearest, each pixel's camera ray
//! asked, a colour per material under the world's lights).
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{CellWalk, MaterialShade, PinholeReference, PixelRays};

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
        let cam = s.add(PinholeReference).named("cam");
        let cells = s.add(CellWalk).named("cells");
        let rays = s.add(PixelRays).named("rays");
        let shade = s.add(MaterialShade).named("shade");
        cam.view(view);
        cells.changes(world);
        rays.camera(cam.camera);
        rays.query(cells.query);
        rays.view(view);
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
