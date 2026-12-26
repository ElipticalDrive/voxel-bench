//! A rasterised world in fog: faces drawn and coloured without a ray, then the world's media
//! gathered along each camera ray up to what was drawn there, found by a walk through the cells.
//! Lossy as its fog is: it asks no light, so a medium shows no shafts and no shadows.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, ExposedFaces, FaceRaster, FaceShade, Fog, LightRays, PinholeCamera,
    ThroughMedia,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s
            .input("camera data")
            .named("view")
            .field("w", 320)
            .field("h", 200)
            .field("media", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let exposed = s.add(ExposedFaces).named("exposed");
        let raster = s.add(FaceRaster).named("raster");
        let shade = s.add(FaceShade).named("shade");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let share = s.add(LightRays).named("share");
        let fog = s.add(Fog).named("fog");
        let seen = s.add(ThroughMedia).named("seen");
        cam.view(view);
        exposed.changes(world);
        raster.camera(cam.camera);
        raster.faces(exposed.faces);
        raster.view(view);
        store.changes(world);
        walk.volume(store.volume);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        share.hits(raster.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(walk.query);
        share.view(view);
        fog.media(world);
        fog.view(view);
        fog.camera(cam.camera);
        fog.sky(world);
        fog.lights(world);
        fog.share(share.share);
        seen.colour(shade.colour);
        seen.view(view);
        seen.camera(cam.camera);
        seen.query(walk.query);
        seen.stretch(fog.stretch);
        seen.transmission(world);
        s.output(seen.colour).named("image");
    }
}
