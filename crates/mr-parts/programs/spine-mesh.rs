//! The spine plus a mesh: the mesh's triangles enter through an input node (here one triangle;
//! a caller sets any mesh), are asked by a brute-force triangle query, its hits given their place
//! in the texture map (where the view asks for textures on meshes), and its query is joined
//! with the voxel walk's, nearest hit wins; primary rays and shading ask the joined query.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, FaceShade, MappedByWeights, PinholeCamera, Primary, QueryJoin, TriangleQuery,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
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
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let tris = s.add(TriangleQuery).named("tris");
        let mapped = s.add(MappedByWeights).named("mapped");
        let join = s.add(QueryJoin).named("join");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        tris.triangles(mesh);
        mapped.inner(tris.query);
        mapped.triangles(mesh);
        mapped.view(view);
        join.first(walk.query);
        join.second(mapped.query);
        prim.camera(cam.camera);
        prim.query(join.query);
        shade.hits(prim.hits);
        shade.materials(world);
        shade.sky(world);
        prim.view(view);
        shade.view(view);
        s.output(shade.colour).named("image");
    }
}
