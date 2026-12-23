//! The reference renderer: reference components only (the camera, the cells kept from the world's
//! changes and each ray met with the nearest, each pixel's camera ray asked, a colour per
//! material under the world's lights). Its input and output nodes are the pipelines' it checks, by name and type: a
//! pipeline compiled is fed with it through them and its outputs compared with these.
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
        let cam = s.node("pinhole_reference").named("cam");
        let cells = s.node("cell_walk").named("cells");
        let rays = s.node("pixel_rays").named("rays");
        let shade = s.node("material_shade").named("shade");
        cam.read("view", view);
        cells.read("changes", world);
        rays.read("camera", cam.out("camera"));
        rays.read("query", cells.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
