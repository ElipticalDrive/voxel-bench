//! Shadows from a world that comes later: the faces drawn follow every change at once, the cells
//! the light rays walk arrive over a link with a delay, each change waiting its turn and none
//! lost. Lossy in time: after a change the shadows are the old world's for as long as the link
//! takes; before the first arrives there are none.
use mr_core::structure::{Build, Gate, Structure};
use mr_parts::parts::{
    ExposedFaces, FaceRaster, LightRays, LinearOctree, LitShade, OctreeStackWalk, PinholeCamera,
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
        let exposed = s.add(ExposedFaces).named("exposed");
        let raster = s.add(FaceRaster).named("raster");
        let store = s.add(LinearOctree).named("store");
        let walk = s.add(OctreeStackWalk).named("walk");
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        exposed.changes(world);
        raster.camera(cam.camera);
        raster.faces(exposed.faces);
        raster.view(view);
        let link = Gate::default().knob("latency", 40);
        store.changes(world.asynchronous().knob("waiting", f64::INFINITY).gate(link));
        walk.volume(store.volume);
        share.hits(raster.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        shade.hits(raster.hits);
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
