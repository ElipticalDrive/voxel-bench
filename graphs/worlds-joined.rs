//! Two worlds in one picture: each enters by an input of its own and is kept its own way, a grid
//! and an octree, every ray asked of both and the nearer hit kept. Both are coloured and lit as
//! the first is. Fed alike they are one world twice; settings of the input `other` (its seed or
//! size) make them two. Nothing is lost.
use mr_core::structure::{Build, Structure};
use mr_parts::parts::{
    Dda, DenseGrid, FaceShade, OctreeStackWalk, PinholeCamera, Primary, QueryJoin, SparseOctree,
};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200);
        let world = s.input("world").named("world");
        let other = s.input("world").named("other");
        let cam = s.add(PinholeCamera).named("cam");
        let store = s.add(DenseGrid).named("store");
        let walk = s.add(Dda).named("walk");
        let tree = s.add(SparseOctree).named("tree");
        let descent = s.add(OctreeStackWalk).named("descent");
        let join = s.add(QueryJoin).named("join");
        let prim = s.add(Primary).named("prim");
        let shade = s.add(FaceShade).named("shade");
        cam.view(view);
        store.changes(world);
        walk.volume(store.volume);
        tree.changes(other);
        descent.volume(tree.volume);
        join.first(walk.query);
        join.second(descent.query);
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
