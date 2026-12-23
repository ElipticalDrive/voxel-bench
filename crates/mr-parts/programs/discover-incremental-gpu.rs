//! Incremental discovery with the volume, its walk, the discoverer, the raster and the shading on
//! the GPU; the blocks still to ask and the kept face set on the host (each a once-a-frame set
//! built from state of their own: hole_tiles' sky and blocks asked, kept_faces' counts by face).
//! The kept set asks exposure of a volume of its own on the host (the world stored twice), so
//! its calls are compiled in rather than made through the device's volume. Crossing each frame:
//! the discoverer's hits to the host, the kept faces to the device, the raster's hits to the host
//! (late, read by both host nodes), the blocks to the device.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let g = s.unit(&["gpu"]).named("g");
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store").within(g);
        let kept_store = s.node("dense_grid").named("kept_store");
        let walk = s.node("dda").named("walk").within(g);
        let holes = s.node("hole_tiles").named("holes").knob("jitter", 1);
        let disc = s.node("corner_discover").named("disc").within(g).knob("sky", 2);
        let kept = s.node("kept_faces").named("kept");
        let raster = s.node("face_raster").named("raster").within(g);
        let shade = s.node("face_shade").named("shade").within(g);
        cam.read("view", view);
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        disc.read("volume", store.out("volume"));
        kept_store.read("changes", world);
        kept.read("volume", kept_store.out("volume"));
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
