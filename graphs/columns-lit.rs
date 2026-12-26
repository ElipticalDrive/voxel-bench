//! A heightfield marched twice over: every column of the screen front to back for what is seen,
//! then rays through the same heightfield for its shadows and for the light arriving from other
//! surfaces. No cell is ever asked. Lossy: a column holds its top alone, so what hangs over is
//! filled down to the ground; the march is exact for level cameras only (this one looks down by
//! its lens' shift).
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    BounceRays, ColumnMarch, HeightMarch, LightRays, LitShade, PinholeCamera, TopSurface,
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
            .field("ty", 20)
            .field("shift", -0.8)
            .field("bounces", 1);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let surface = s.add(TopSurface).named("surface");
        let march = s.add(ColumnMarch).named("march");
        let rays = s.add(HeightMarch).named("rays");
        let share = s.add(LightRays).named("share");
        let arriving = s.add(BounceRays).named("arriving");
        let shade = s.add(LitShade).named("shade");
        cam.view(view);
        surface.changes(world);
        march.camera(cam.camera);
        march.heightfield(surface.heightfield);
        march.view(view);
        rays.heightfield(surface.heightfield);
        arriving.materials(world);
        arriving.sky(world);
        arriving.lights(world);
        arriving.query(rays.query);
        arriving.share(share.share);
        arriving.view(view);
        share.hits(march.hits);
        share.camera(cam.camera);
        share.lights(world);
        share.query(rays.query);
        share.view(view);
        shade.hits(march.hits);
        shade.materials(world);
        shade.sky(world);
        shade.lights(world);
        shade.camera(cam.camera);
        shade.share(share.share);
        shade.query(rays.query);
        shade.view(view);
        shade.arriving(arriving.arriving);
        s.output(shade.colour).named("image");
    }
}
