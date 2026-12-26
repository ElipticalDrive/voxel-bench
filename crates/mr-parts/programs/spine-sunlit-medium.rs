//! The spine shaded under the world's lights, seen through the world's media lit by its lights: light
//! shafts by sunlit_medium over the stretches of the camera's rays through_media walks. The share of each light a hit or a point of a medium sees is found by one
//! node, by shadow rays through the same walk.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, LightRays, LitShade, PinholeCamera, Primary, SunlitMedium, ThroughMedia,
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
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        let shafts = s.add(SunlitMedium).named("shafts");
        let seen = s.add(ThroughMedia).named("seen");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        share.hits(prim.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        prim.view(view);
        shade.view(view);
        shafts.media(world);
        shafts.view(view);
        shafts.camera(cam.camera);
        shafts.sky(world);
        shafts.lights(world);
        shafts.share(share.share);
        seen.colour(shade.colour);
        seen.view(view);
        seen.camera(cam.camera);
        seen.query(walk.query);
        seen.stretch(shafts.stretch);
        seen.transmission(world);
        s.output(seen.colour).named("image");
    }
}
