//! The solid cells merged into the boxes of an octree, each box drawn over the pixels it covers,
//! the nearest kept: neither faces nor rays through cells. Nothing is lost but the device's
//! rounding.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{BoxRaster, FaceShade, OctreeBlocks, PinholeCamera};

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
        let boxes = s.add(OctreeBlocks).named("boxes");
        let raster = s.add(BoxRaster).named("raster").within(gpu);
        let shade = s.add(FaceShade).named("shade").within(gpu);
        cam.view(view);
        boxes.changes(world);
        raster.camera(cam.camera);
        raster.blocks(boxes.blocks);
        raster.view(view);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
