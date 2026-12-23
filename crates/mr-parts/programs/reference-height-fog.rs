//! The reference renderer with height fog: the reference renderer's nodes, and the
//! reference of height fog ahead of the output, led by the rays' hits. What a pipeline with
//! it is checked against, when the user names it for that pipeline.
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
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_reference").named("cam");
        let cells = s.node("cell_walk").named("cells");
        let rays = s.node("pixel_rays").named("rays");
        let shade = s.node("material_shade").named("shade");
        let post = s.node("height_fog_reference").named("post");
        cam.read("view", view);
        cells.read("changes", world);
        rays.read("camera", cam.out("camera"));
        rays.read("query", cells.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        shade.read("materials", world);
        shade.read("lights", world);
        shade.read("view", view);
        post.read("colour", shade.out("colour"));
        post.read("hits", rays.out("hits"));
        post.read("lights", world);
        post.read("view", view);
        s.output(post.out("fogged")).named("image");
    }
}
