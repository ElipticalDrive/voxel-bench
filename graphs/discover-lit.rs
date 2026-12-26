//! Discovery lit by what it found: a few rays find the faces in sight, the faces found are kept
//! from frame to frame and drawn, and shadows are cast by those faces alone, as triangles in a
//! hierarchy. No light ray asks the world. Lossy: a face out of sight, often one turned to the
//! light, casts no shadow, and something small between agreeing rays is missed.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    CornerDiscover, Dda, DenseGrid, FaceRaster, FacesToTriangles, HoleTiles, KeptFaces,
    LightRays, LitShade, PinholeCamera, TriangleBvh,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let holes = s.add(HoleTiles).named("holes").knob("jitter", 1);
        let disc = s.add(CornerDiscover).named("disc").knob("sky", 2);
        let kept = s.add(KeptFaces).named("kept");
        let raster = s.add(FaceRaster).named("raster");
        let tris = s.add(FacesToTriangles).named("tris");
        let found = s.add(TriangleBvh).named("found");
        let share = s.add(LightRays).named("share");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        holes.hits(raster.hits.late());
        holes.changes(world);
        holes.camera(cam.camera);
        holes.view(view);
        disc.volume(store.volume);
        disc.camera(cam.camera);
        disc.query(walk.query);
        disc.first(holes.tiles);
        disc.tiles(disc.children.iterated());
        disc.view(view);
        kept.volume(store.volume);
        kept.hits(disc.hits);
        kept.last(kept.faces.late());
        kept.drawn(raster.hits.late());
        raster.camera(cam.camera);
        raster.view(view);
        raster.faces(kept.faces);
        tris.faces(kept.faces);
        tris.view(view);
        found.triangles(tris.triangles);
        share.hits(raster.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(found.query);
        share.view(view);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        shade.query(found.query);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
