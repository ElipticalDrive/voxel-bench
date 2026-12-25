//! Incremental discovery: the blocks of the screen still to ask (where the frame before drew a
//! hole that is not known sky, where the view changed or a changed cell is seen, one in `period`
//! in turn), as tiles accepted where their corner rays meet one face (lossy:
//! something small between agreeing corners is missed), the faces they meet joined with the set
//! kept from the frame before (a late edge; faces leave when no longer exposed or not met for
//! `keep` frames, a face still drawn counting as met), the set rasterised and shaded.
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
        let view = s.input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let holes = s.add(HoleTiles).named("holes").knob("jitter", 1);
        let disc = s.add(CornerDiscover).named("disc").knob("sky", 2);
        let kept = s.add(KeptFaces).named("kept");
        let raster = s.add(FaceRaster).named("raster");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        disc.volume(store.volume);
        kept.volume(store.volume);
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
