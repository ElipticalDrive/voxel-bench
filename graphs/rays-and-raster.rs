//! One world found two ways at once: by a ray per pixel through its cells and by drawing its
//! faces, each shaded alike and handed out as a picture of its own, `rays` and `raster`, to be
//! held against each other. Nothing is lost by either.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, ExposedFaces, FaceRaster, FaceShade, PinholeCamera, Primary};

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
        let prim = s.add(Primary).named("prim");
        let exposed = s.add(ExposedFaces).named("exposed");
        let raster = s.add(FaceRaster).named("raster");
        let cast = s.add(FaceShade).named("cast");
        let drawn = s.add(FaceShade).named("drawn");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        exposed.changes(world);
        raster.camera(cam.camera);
        raster.faces(exposed.faces);
        raster.view(view);
        cast.hits(prim.hits);
        cast.materials(world);
        cast.sky(world);
        cast.view(view);
        drawn.hits(raster.hits);
        drawn.materials(world);
        drawn.sky(world);
        drawn.view(view);
        s.output(cast.colour).named("rays");
        s.output(drawn.colour).named("raster");
    }
}
