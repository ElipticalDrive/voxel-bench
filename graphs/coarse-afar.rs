//! Detail by distance: the cells merged into cubes that double in size with the distance from the
//! camera, rays walking the coarsened volume. Lossy: a cube holds one material for all its cells
//! and is solid where any of them is, so far things are blocky and thin gaps between them closed.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, PinholeCamera, Primary, VolumeMips};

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
        let coarse = s.add(VolumeMips).named("coarse").knob("coarseness", 3);
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        coarse.volume(store.volume);
        coarse.camera(cam.camera);
        coarse.view(view);
        walk.volume(coarse.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
