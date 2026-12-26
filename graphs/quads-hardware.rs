//! The device's own ray queries over a mesh of the world: exposed faces merged into quads, two
//! triangles each, in an acceleration structure the hardware walks. Needs a device with ray
//! queries. Lossy by rounding; which of two triangles met at one distance is hit is the device's
//! to say.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    FaceShade, GreedyFaces, HardwareTriangleQuery, PinholeCamera, Primary, QuadsToTriangles,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let gpu = s.unit(&["gpu"]).named("gpu");
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let quads = s.add(GreedyFaces).named("quads");
        let tris = s.add(QuadsToTriangles).named("tris");
        let rays = s.add(HardwareTriangleQuery).named("rays");
        let prim = s.add(Primary).named("prim").within(gpu);
        let shade = s.add(FaceShade).named("shade").within(gpu);
        cam.view(view);
        quads.changes(world);
        tris.quads(quads.quads);
        rays.triangles(tris.triangles);
        prim.camera(cam.camera);
        prim.query(rays.query);
        prim.view(view);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
