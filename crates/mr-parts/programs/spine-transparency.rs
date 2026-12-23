//! The spine through panes: the walk of cells (it gives where a ray leaves a cell), primary rays
//! and shading front to back through surfaces letting light through, the walk asked again behind
//! each. Checked against reference-transparency, whose ends it has.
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
        let cam = s.node("pinhole_camera").named("cam");
        let cells = s.node("cell_walk").named("cells");
        let rays = s.node("primary").named("rays");
        let shade = s.node("transparent_shadows").named("shade");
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
