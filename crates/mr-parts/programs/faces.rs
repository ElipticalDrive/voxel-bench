//! Rasterised faces: the world's exposed faces scattered into the screen, nearest wins, then the
//! spine's shading.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{ExposedFaces, FaceRaster, FaceShade, PinholeCamera};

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
        let exposed = s.add(ExposedFaces).named("exposed");
        let raster = s.add(FaceRaster).named("raster");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        exposed.changes(world);
        raster.camera(cam.camera);
        raster.faces(exposed.faces);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        raster.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
