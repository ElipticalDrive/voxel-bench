//! The spine through panes: the walk of cells (where a ray leaves a cell given by its type),
//! primary rays, the share of each light by rays through the panes, per colour, and shading front
//! to back through surfaces letting light through, the walk asked again behind each.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{CellWalk, LightRays, LitShade, PinholeCamera, Primary};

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
            .field("transparency", 1)
            .field("coloured_shadows", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let cells = s.add(CellWalk).named("cells");
        let rays = s.add(Primary).named("rays");
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        cells.changes(world);
        rays.camera(cam.camera);
        rays.query(cells.query);
        rays.view(view);
        share.hits(rays.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(cells.query);
        share.pictures(world);
        share.transmission(world);
        share.view(view);
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.pictures(world);
        shade.transmission(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        shade.query(cells.query);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
