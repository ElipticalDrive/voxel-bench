//! The world's solid cells merged into blocks, asked through a bounding volume hierarchy over
//! them.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{BoxBvhQuery, BoxList, FaceShade, PinholeCamera, Primary};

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
        let cam = s.add(PinholeCamera).named("cam");
        let boxes = s.add(BoxList).named("boxes");
        let bvh = s.add(BoxBvhQuery).named("bvh");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        boxes.changes(world);
        bvh.blocks(boxes.blocks);
        prim.query(bvh.query);
        prim.camera(cam.camera);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
