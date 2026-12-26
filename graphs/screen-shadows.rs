//! Shadows found in the picture itself: the rays to the lights ask no world but the hits of the
//! view, each pixel a slab behind what it met. What casts a shadow need not be kept anywhere else.
//! Lossy: what the camera does not see casts none, and what stands behind a thing seen is taken to
//! be as thick as the slab.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, LightRays, LinearScreenTrace, LitShade, PinholeCamera, Primary,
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
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let trace = s.add(LinearScreenTrace).named("trace");
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        trace.hits(prim.hits);
        trace.camera(cam.camera);
        trace.view(view);
        share.hits(prim.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(trace.query);
        share.view(view);
        shade.hits(prim.hits);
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
