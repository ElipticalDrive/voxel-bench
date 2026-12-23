//! Incremental discovery: the blocks of the screen still to ask (where the frame before drew a
//! hole that is not known sky, where the view changed or a changed cell is seen, one in `period`
//! in turn), as tiles accepted where their corner rays meet one face (lossy:
//! something small between agreeing corners is missed), the faces they meet joined with the set
//! kept from the frame before (a late edge; faces leave when no longer exposed or not met for
//! `keep` frames, a face still drawn counting as met), the set rasterised and shaded.
use mr_core::structure::{Build, Structure};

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
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        let holes = s.node("hole_tiles").named("holes").knob("jitter", 1);
        let disc = s.node("corner_discover").named("disc").knob("sky", 2);
        let kept = s.node("kept_faces").named("kept");
        let raster = s.node("face_raster").named("raster");
        let shade = s.node("face_shade").named("shade");
        cam.read("view", view);
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        disc.read("volume", store.out("volume"));
        kept.read("volume", store.out("volume"));
        disc.read("camera", cam.out("camera"));
        raster.read("camera", cam.out("camera"));
        disc.read("query", walk.out("query"));
        disc.read("tiles", holes.out("tiles"));
        holes.read("hits", raster.out("hits")).late();
        holes.read("changes", world);
        holes.read("camera", cam.out("camera"));
        disc.read("tiles", disc.out("children")).iterated();
        kept.read("hits", disc.out("hits"));
        kept.read("last", kept.out("faces")).late();
        kept.read("drawn", raster.out("hits")).late();
        raster.read("faces", kept.out("faces"));
        shade.read("hits", raster.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        holes.read("view", view);
        disc.read("view", view);
        raster.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
