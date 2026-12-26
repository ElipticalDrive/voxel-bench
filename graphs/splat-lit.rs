//! Points splatted, lit by rays: one point per cell with a side in the open, the nearest per pixel
//! kept, then the share of each light each hit sees found by rays through the cells themselves.
//! Lossy: a point covers the pixels whose rays pass its centre within its cube, so an edge is
//! ragged and which side of a cell is met is not known as a face's is.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, KeptPoints, LightRays, LitShade, PinholeCamera, PointSplat};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let points = s.add(KeptPoints).named("points");
        let splat = s.add(PointSplat).named("splat");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        points.changes(world);
        splat.camera(cam.camera);
        splat.points(points.points);
        splat.view(view);
        store.changes(world);
        walk.volume(store.volume);
        share.hits(splat.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        shade.hits(splat.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        shade.query(walk.query);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
