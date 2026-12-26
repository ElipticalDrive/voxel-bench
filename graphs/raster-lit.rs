//! A rasteriser with traced shadows: the exposed faces merged greedily into quads, their triangles
//! drawn by the GPU's rasteriser, and only the shadows asked of rays, through the cells kept in
//! bricks. The mesh and the bricks are made on the host, all else runs on the device. Lossy by the
//! device's rounding alone: quads of different sizes meet at edges each decided for itself.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    BrickMap, Dda, GreedyFaces, HardwareTriangleRaster, LightRays, LitShade, PinholeCamera,
    QuadsToTriangles,
};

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
        let quads = s.add(GreedyFaces).named("quads");
        let tris = s.add(QuadsToTriangles).named("tris");
        let raster = s.add(HardwareTriangleRaster).named("raster").within(gpu);
        let store = s.add(BrickMap).named("store");
        let walk = s.add(Dda).named("walk").within(gpu);
        let share = s.add(LightRays).named("share").within(gpu);
        let shade = s.add(LitShade).named("shade").within(gpu);
        cam.view(view);
        quads.changes(world);
        tris.quads(quads.quads);
        raster.triangles(tris.triangles);
        raster.camera(cam.camera);
        raster.view(view);
        store.changes(world);
        walk.volume(store.volume);
        share.hits(raster.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        shade.query(walk.query);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
