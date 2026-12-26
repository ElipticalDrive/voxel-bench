//! A mesh turned into cells: every cell a triangle passes through filled, kept and walked as a
//! world of its own, joined with the world's. Lossy as a picture of the mesh, a cell being its
//! finest detail; the cells filled are exactly those its triangles touch.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    ConservativeVoxels, Dda, DenseGrid, FaceShade, HashedCells, PinholeCamera, Primary,
    QueryJoin,
};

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
        let world = s.input("world").named("world");
        let cam = s.add(PinholeCamera).named("cam");
        let cells = s.add(ConservativeVoxels).named("cells");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let mesh_store = s.add(HashedCells).named("mesh_store");
        let mesh_walk = s.add(Dda).named("mesh_walk");
        let join = s.add(QueryJoin).named("join");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        cells.triangles(mesh);
        store.changes(world);
        walk.volume(store.volume);
        mesh_store.changes(cells.changes);
        mesh_walk.volume(mesh_store.volume);
        join.first(walk.query);
        join.second(mesh_walk.query);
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
