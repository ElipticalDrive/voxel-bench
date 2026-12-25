//! The spine with its world streamed: each value the caller sets at the world input (the world,
//! then edits) waits for the storage and reaches it in a frame of its own; any number may wait,
//! so none is lost.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, PinholeCamera, Primary};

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
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world.asynchronous().knob("waiting", f64::INFINITY));
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
