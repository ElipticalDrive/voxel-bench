//! The reference renderer through panes: its camera, cells and rays, shaded back to front in f64
//! through surfaces letting light through. What a pipeline with transparency is checked against.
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
            .field("textures", 1)
            .field("transparency", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_reference").named("cam");
        let cells = s.node("cell_walk").named("cells");
        let rays = s.node("pixel_rays").named("rays");
        let shade = s.node("transparent_reference").named("shade");
        cam.read("view", view);
        cells.read("changes", world);
        rays.read("camera", cam.out("camera"));
        rays.read("query", cells.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        shade.read("lights", world);
        shade.read("pictures", world);
        shade.read("camera", cam.out("camera"));
        shade.read("query", cells.out("query"));
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
