//! Rasterised faces: the world's exposed faces scattered into the screen, nearest wins, then the
//! spine's shading. Its reference is the spine's.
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
        let exposed = s.node("exposed_faces").named("exposed");
        let raster = s.node("face_raster").named("raster");
        let shade = s.node("face_shade").named("shade");
        cam.read("view", view);
        exposed.read("changes", world);
        raster.read("camera", cam.out("camera"));
        raster.read("faces", exposed.out("faces"));
        shade.read("hits", raster.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        raster.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
