//! The spine shaded by face direction, seen through the world's media towards the sky: fog of
//! whatever shape the world describes, by fog along the camera's rays through the same walk. The
//! shares of the lights are there for any medium standing in fog's place; fog asks none, so for it
//! they are not found.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, FaceShade, Fog, LightRays, PinholeCamera, Primary, ThroughMedia,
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
        let shade = s.add(FaceShade).named("shade");
        let share = s.add(LightRays).named("share");
        let fog = s.add(Fog).named("fog");
        let seen = s.add(ThroughMedia).named("seen");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        share.hits(prim.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        fog.media(world);
        fog.view(view);
        fog.camera(cam.camera);
        fog.sky(world);
        fog.lights(world);
        fog.share(share.share);
        seen.colour(shade.colour);
        seen.view(view);
        seen.camera(cam.camera);
        seen.query(walk.query);
        seen.stretch(fog.stretch);
        seen.transmission(world);
        s.output(seen.colour).named("image");
    }
}
