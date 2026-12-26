//! Temporal supersampling: each pixel's ray moved within the pixel frame by frame, the last
//! frame's colours fetched from where that frame's camera saw the same point, held to the spread
//! of the pixel's neighbours now and blended with this frame's. Three late edges carry the
//! colours, the hits and the view of the frame before. Lossy: a history moved is blended from four
//! pixels, and one held to its neighbours forgets what is thinner than they are.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    BilinearReprojection, Dda, DenseGrid, FaceShade, JitteredRays, PinholeCamera,
    VarianceClipHistory,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let before = s.add(PinholeCamera).named("before");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let rays = s.add(JitteredRays).named("rays");
        let shade = s.add(FaceShade).named("shade");
        let moved = s.add(BilinearReprojection).named("moved");
        let blend = s.add(VarianceClipHistory).named("blend");
        cam.view(view);
        before.view(view.late());
        store.changes(world);
        walk.volume(store.volume);
        rays.camera(cam.camera);
        rays.query(walk.query);
        rays.view(view);
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        moved.colour(shade.colour);
        moved.last(blend.colour.late());
        moved.hits(rays.hits);
        moved.last_hits(rays.hits.late());
        moved.camera(cam.camera);
        moved.last_camera(before.camera);
        moved.view(view);
        blend.colour(shade.colour);
        blend.last(moved.colour);
        blend.view(view);
        s.output(blend.colour).named("image");
    }
}
