//! Faces drawn by the GPU's rasteriser, shading on the GPU too: the faces found on the CPU,
//! scattered into the screen there, nearest wins. Its reference is the spine's.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let gpu = s.unit(&["gpu"]).named("gpu");
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        let exposed = s.node("exposed_faces").named("exposed");
        let raster = s.node("hardware_face_raster").named("raster").within(gpu);
        let shade = s.node("face_shade").named("shade").within(gpu);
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
