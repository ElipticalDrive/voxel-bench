//! Half the pixels' hits filled in from their neighbours before shading, in a checkerboard, so
//! that material and light are found for what the neighbour met: the loss of casting half the
//! rays, seen beside a whole picture. Lossy: along every edge half the pixels are a neighbour's.
//! All the rays are cast here, half thrown away; it shows the loss, not the saving.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{CheckerFill, Dda, DenseGrid, FaceShade, PinholeCamera, Primary};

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
        let fill = s.add(CheckerFill).named("fill");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        fill.hits(prim.hits);
        fill.view(view);
        shade.hits(fill.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
