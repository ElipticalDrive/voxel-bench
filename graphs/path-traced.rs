//! Light followed by chance, gathered over frames: rays moved within their pixels and one bounce to
//! the light other surfaces send, both drawn anew each frame, a ray to each light, and without
//! bounces how open the sky is along directions that stay, averaged with the frames before over a
//! late edge. Lossy: one bounce and no more, noise that the averaging lessens and never ends (the
//! less a new frame weighs in `kept`, the calmer), and a trail behind what moves.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    AmbientOcclusion, BounceRays, Dda, DenseGrid, JitteredRays, LightRays, LitShade,
    PinholeCamera, TemporalAccumulate,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s
            .input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("bounces", 1)
            .field("occlusion", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let rays = s.add(JitteredRays).named("rays");
        let share = s.add(LightRays).named("share");
        let openness = s.add(AmbientOcclusion).named("openness");
        let arriving = s.add(BounceRays).named("arriving");
        let shade = s.add(LitShade).named("shade");
        let kept = s.add(TemporalAccumulate).named("kept");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        rays.camera(cam.camera);
        rays.query(walk.query);
        rays.view(view);
        openness.query(walk.query);
        openness.view(view);
        arriving.materials(world);
        arriving.sky(world);
        arriving.lights(world);
        arriving.query(walk.query);
        arriving.share(share.share);
        arriving.view(view);
        share.hits(rays.hits);
        share.camera(rays.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        shade.hits(rays.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(rays.camera);
        shade.share(share.share);
        shade.query(walk.query);
        shade.view(view);
        shade.openness(openness.openness);
        shade.arriving(arriving.arriving);
        kept.colour(shade.colour);
        kept.last(kept.colour.late());
        kept.view(view);
        s.output(kept.colour).named("image");
    }
}
