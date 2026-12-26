//! One world, two cameras: the picture and beside it a map, seen straight down by parallel rays,
//! both asking the one walk through the one store. Two outputs, `image` and `map`, each of its own
//! view input. Nothing is lost.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, OrthographicCamera, PinholeCamera, Primary};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let above = s
            .input("camera data")
            .named("above")
            .field("w", 160)
            .field("h", 160)
            .field("x", 16)
            .field("y", 60)
            .field("z", 16)
            .field("tx", 16)
            .field("ty", 0)
            .field("tz", 16.01)
            .field("height", 40);
        let cam = s.add(PinholeCamera).named("cam");
        let over = s.add(OrthographicCamera).named("over");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let down = s.add(Primary).named("down");
        let shade = s.add(FaceShade).named("shade");
        let drawn = s.add(FaceShade).named("drawn");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        over.view(above);
        down.camera(over.camera);
        down.query(walk.query);
        down.view(above);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        drawn.hits(down.hits);
        drawn.materials(world);
        drawn.sky(world);
        drawn.view(above);
        s.output(shade.colour).named("image");
        s.output(drawn.colour).named("map");
    }
}
