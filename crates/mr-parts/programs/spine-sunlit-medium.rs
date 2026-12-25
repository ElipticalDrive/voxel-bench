//! The spine shaded under the world's lights by shadow rays, seen through the world's media lit
//! by its lights: light shafts by sunlit_medium, its shadow rays cast through the same walk.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, PinholeCamera, Primary, SoftShadows, SunlitMedium};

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
            .field("media", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(SoftShadows).named("shade");
        let seen = s.add(SunlitMedium).named("seen");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.query(walk.query);
        prim.view(view);
        shade.view(view);
        seen.colour(shade.colour);
        seen.view(view);
        seen.sky(world);
        seen.lights(world);
        seen.media(world);
        seen.camera(cam.camera);
        seen.query(walk.query);
        s.output(seen.colour).named("image");
    }
}
