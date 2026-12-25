//! Quadtree discovery: screen tiles split round by round (the discoverer's children come back to
//! its own tiles, iterated) until single pixels, which ask the walk.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, PinholeCamera, QuadtreeDiscover, ScreenTiles};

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
        let seed = s.add(ScreenTiles).named("seed");
        let disc = s.add(QuadtreeDiscover).named("disc");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        disc.volume(store.volume);
        disc.camera(cam.camera);
        disc.query(walk.query);
        disc.tiles(seed.tiles);
        disc.tiles(disc.children.iterated());
        shade.hits(disc.hits);
        shade.materials(world);
        shade.sky(world);
        seed.view(view);
        disc.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
