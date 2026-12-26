//! Rays begun where the last frame met something: each pixel's ray starts a little before the
//! distance the same pixel's had a frame ago (the hits come back over a late edge), so the empty
//! space before it is passed over. Lossy: a surface come nearer than that since is missed, until
//! the frame after; a still view of a still world loses nothing.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, LastDistanceRays, PinholeCamera};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let rays = s.add(LastDistanceRays).named("rays");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        rays.camera(cam.camera);
        rays.query(walk.query);
        rays.view(view);
        rays.hint(rays.hits.late());
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
