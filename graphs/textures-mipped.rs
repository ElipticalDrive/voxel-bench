//! Textures read at the size they are seen: every texture's smaller copies made once by a node of
//! their own, the shading reading the copies whose texels are as large as the pixel's footprint.
//! Lossy: a texture seen at a slant is blurred along its long side unless more samples are asked
//! for.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, PictureLevels, PinholeCamera, Primary};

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
            .field("textures", 1)
            .field("mip_levels", 1)
            .field("footprint", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let prim = s.add(Primary).named("prim");
        let levels = s.add(PictureLevels).named("levels");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        prim.camera(cam.camera);
        prim.query(walk.query);
        prim.view(view);
        levels.pictures(world);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        shade.pictures(world);
        shade.levels(levels.levels);
        s.output(shade.colour).named("image");
    }
}
