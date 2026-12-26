//! A mesh's copies laid out as triangles, every one drawn into tiles of the screen on the host:
//! the other way to many meshes, all memory and no search. Meshes alone, no cells are drawn.
//! Nothing is lost but rounding.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{FaceShade, InstanceCopies, PinholeCamera, TileBinnedTriangles};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let mesh = s
            .input("triangles")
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
        let copies = s
            .input("instances")
            .named("copies")
            .field("m00", 1)
            .field("m11", 1)
            .field("m22", 1)
            .field("m03", 3)
            .field("m13", 2)
            .field("m23", -3);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let laid = s.add(InstanceCopies).named("laid");
        let raster = s.add(TileBinnedTriangles).named("raster");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        laid.triangles(mesh);
        laid.instances(copies);
        raster.triangles(laid.triangles);
        raster.camera(cam.camera);
        raster.view(view);
        shade.hits(raster.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
