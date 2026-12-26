//! A mesh standing many times in a world of cells: one hierarchy over the mesh, one over its
//! copies, a ray carried into each copy's own space, the nearer of mesh and cells kept. A copy
//! costs its twelve numbers. The mesh and where its copies stand enter as inputs (here one
//! triangle, moved once). Nothing is lost but rounding.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{Dda, DenseGrid, FaceShade, PinholeCamera, Primary, QueryJoin, TriangleSahBvh};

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
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let tris = s.add(TriangleSahBvh).named("tris");
        let join = s.add(QueryJoin).named("join");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        tris.triangles(mesh);
        tris.instances(copies);
        join.first(walk.query);
        join.second(tris.query);
        prim.camera(cam.camera);
        prim.query(join.query);
        prim.view(view);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
