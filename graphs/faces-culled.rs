//! The world's exposed faces, those turned away from the eye left out on the host, the rest drawn
//! by the GPU's rasteriser: a face that could not be seen from there never reaches the device.
//! Nothing is lost but the device's rounding.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{DirectedFaces, ExposedFaces, FaceShade, HardwareFaceRaster, PinholeCamera};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let gpu = s.unit(&["gpu"]).named("gpu");
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let exposed = s.add(ExposedFaces).named("exposed");
        let turned = s.add(DirectedFaces).named("turned");
        let raster = s.add(HardwareFaceRaster).named("raster").within(gpu);
        let shade = s.add(FaceShade).named("shade").within(gpu);
        cam.view(view);
        exposed.changes(world);
        turned.faces(exposed.faces);
        turned.view(view);
        raster.camera(cam.camera);
        raster.faces(turned.faces);
        raster.view(view);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
