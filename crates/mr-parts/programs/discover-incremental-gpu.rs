//! Incremental discovery with the volume, its walk, the discoverer, the raster and the shading on
//! the GPU; the blocks still to ask and the kept face set on the host (each a once-a-frame set
//! built from state of their own: hole_tiles' sky and blocks asked, kept_faces' counts by face).
//! The kept set asks exposure of a volume of its own on the host (the world stored twice), so
//! its calls are compiled in rather than made through the device's volume. Crossing each frame:
//! the discoverer's hits to the host, the kept faces to the device, the raster's hits to the host
//! (late, read by both host nodes), the blocks to the device.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    CornerDiscover, Dda, DenseGrid, FaceRaster, FaceShade, HoleTiles, KeptFaces, PinholeCamera,
};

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
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store").within(g);
        let kept_store = s.add(DenseGrid).named("kept_store");
        let walk = s.add(Dda).named("walk").within(g);
        let holes = s.add(HoleTiles).named("holes").knob("jitter", 1);
        let disc = s.add(CornerDiscover).named("disc").within(g).knob("sky", 2);
        let kept = s.add(KeptFaces).named("kept");
        let raster = s.add(FaceRaster).named("raster").within(g);
        let shade = s.add(FaceShade).named("shade").within(g);
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        disc.volume(store.volume);
        kept_store.changes(world);
        kept.volume(kept_store.volume);
        disc.camera(cam.camera);
        raster.camera(cam.camera);
        disc.query(walk.query);
        disc.tiles(holes.tiles);
        holes.hits(raster.hits.late());
        holes.changes(world);
        holes.camera(cam.camera);
        disc.tiles(disc.children.iterated());
        kept.hits(disc.hits);
        kept.last(kept.faces.late());
        kept.drawn(raster.hits.late());
        raster.faces(kept.faces);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        holes.view(view);
        disc.view(view);
        raster.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
