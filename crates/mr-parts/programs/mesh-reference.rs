//! The reference of mesh: the mesh alone asked by reference components (the camera, the
//! triangles tried in turn, each pixel's camera ray, a colour per material under the world's
//! lights). What a pipeline of a mesh alone is checked against, when the user names it for that
//! pipeline.
use mr_core::structure::{Build, Structure};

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
        let mesh = s.input("triangles")
            .named("mesh")
            .field("ax", 6)
            .field("ay", 1)
            .field("az", 6)
            .field("bx", 14)
            .field("by", 9)
            .field("bz", 4)
            .field("cx", 4)
            .field("cy", 7)
            .field("cz", 14)
            .field("material", 6);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_reference").named("cam");
        let tris = s.node("triangle_walk").named("tris");
        let rays = s.node("pixel_rays").named("rays");
        let shade = s.node("material_shade").named("shade");
        cam.read("view", view);
        tris.read("triangles", mesh);
        rays.read("camera", cam.out("camera"));
        rays.read("query", tris.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
