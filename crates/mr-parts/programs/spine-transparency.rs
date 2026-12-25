//! The spine through panes: the walk of cells (where a ray leaves a cell given by its type),
//! primary rays and shading front to back through surfaces letting light through, the walk asked
//! again behind each.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{CellWalk, PinholeCamera, Primary, SoftShadows};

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
        let cam = s.add(PinholeCamera).named("cam");
        let cells = s.add(CellWalk).named("cells");
        let rays = s.add(Primary).named("rays");
        let shade = s.add(SoftShadows).named("shade");
        cam.view(view);
        cells.changes(world);
        rays.camera(cam.camera);
        rays.query(cells.query);
        rays.view(view);
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.pictures(world);
        shade.transmission(world);
        shade.camera(cam.camera);
        shade.query(cells.query);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
