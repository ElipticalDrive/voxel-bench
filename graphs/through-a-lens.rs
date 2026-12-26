//! A camera's faults put on a finished picture: what lies off the focus blurred by its distance,
//! bright places bleeding, a film's curve, then eight bits a channel by a blue-noise pattern, the
//! steps hidden in fine grain. Lossy by design throughout: each pixel blurs by its own distance,
//! so a far one takes in near neighbours, and the picture goes out in 256 levels.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    AcesTone, Bloom, BlueNoiseDither, Dda, DenseGrid, DepthOfField, FaceShade, PinholeCamera,
    Primary,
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
        let focus = s.add(DepthOfField).named("focus");
        let glow = s.add(Bloom).named("glow");
        let film = s.add(AcesTone).named("film");
        let grain = s.add(BlueNoiseDither).named("grain");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        focus.colour(shade.colour);
        focus.hits(prim.hits);
        focus.view(view);
        glow.colour(focus.colour);
        glow.view(view);
        film.colour(glow.colour);
        film.view(view);
        grain.colour(film.colour);
        grain.view(view);
        s.output(grain.colour).named("image");
    }
}
