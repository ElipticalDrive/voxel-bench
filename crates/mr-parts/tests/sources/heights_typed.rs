//! A heightfield march: one ray per pixel, each stepped column by column over the world's top
//! surface, then the spine's shading. Any camera. As `programs/heights.rs` builds it, its rays'
//! hits and its shading placed as nodes of their node types, the rest by name.
use mr_core::structure::{Build, Structure};
use mr_parts::{
    edges::{camera_data::View, the_world::World},
    parts::{FaceShade, Primary},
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
            .field("ty", 20)
            .field("shift", -0.8)
            .field("lighting", 1)
            .holding::<View>();
        let world = s.input("world").named("world").holding::<World>();
        let cam = s.node("pinhole_camera").named("cam");
        let surface = s.node("top_surface").named("surface");
        let walk = s.node("height_march").named("walk");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.read("view", view);
        surface.read("changes", world);
        walk.read("heightfield", surface.out("heightfield"));
        prim.camera(cam.out("camera")).query(walk.out("query"));
        shade.hits(prim.hits).materials(world).lights(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
