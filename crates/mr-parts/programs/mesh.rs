//! A mesh alone (spine-mesh without the voxels): the camera, the triangles from an input
//! node asked by the brute-force triangle query, primary rays, shading.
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
        let cam = s.node("pinhole_camera").named("cam");
        let tris = s.node("triangle_query").named("tris");
        let prim = s.node("primary").named("prim");
        let shade = s.node("face_shade").named("shade");
        cam.read("view", view);
        tris.read("triangles", mesh);
        prim.read("camera", cam.out("camera"));
        prim.read("query", tris.out("query"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        prim.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    }
}
