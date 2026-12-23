//! The reference renderer under the world's lights with shadows, seen through the world's media:
//! the reference renderer's camera, cells and rays, shaded by the reference of shadow rays and
//! seen through the media by the reference of light shafts. What a pipeline with media lit by the
//! world's lights is checked against.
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
            .field("media", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_reference").named("cam");
        let cells = s.node("cell_walk").named("cells");
        let rays = s.node("pixel_rays").named("rays");
        let shade = s.node("shadow_reference").named("shade");
        let seen = s.node("sunlit_medium_reference").named("seen");
        cam.read("view", view);
        cells.read("changes", world);
        rays.read("camera", cam.out("camera"));
        rays.read("query", cells.out("query"));
        rays.read("view", view);
        shade.read("hits", rays.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        shade.read("lights", world);
        shade.read("camera", cam.out("camera"));
        shade.read("query", cells.out("query"));
        shade.read("view", view);
        seen.read("colour", shade.out("colour"));
        seen.read("view", view);
        seen.read("sky", world);
        seen.read("lights", world);
        seen.read("media", world);
        seen.read("camera", cam.out("camera"));
        seen.read("query", cells.out("query"));
        s.output(seen.out("colour")).named("image");
    }
}
