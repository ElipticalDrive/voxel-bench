//! The reference of a face set kept across frames (hits + last + volume -> faces), keeping no
//! count of its own: the faces of `last` and those this frame's hits meet (a hit's cell, the
//! axis of its orientation where its component is largest in size, signed; ties to the lower
//! axis), each once, each kept where the volume has it exposed (its cell solid, the cell its
//! normal points to empty), with the volume's material. In order: `last`'s, then the hits' by
//! pixel. The hits `drawn` (the frame before's picture, for what keeps a count) are not read
//! beyond their presence: with no count, every face given is kept.
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    field,
    ray_query::{self, Full, Hit, Orientation, Set},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

/// The face `h` meets, if it is a hit with an orientation.
fn face<S: Set>(h: &Hit<S>) -> Option<Face> {
    let n = h.part::<Orientation>();
    let mut a = 0;
    for b in 1..3 {
        if n[b].abs() > n[a].abs() {
            a = b;
        }
    }
    if h.material == 0 || n[a] == 0.0 {
        return None;
    }
    let mut normal = [0i8; 3];
    normal[a] = if n[a] > 0.0 { 1 } else { -1 };
    Some(Face { cell: h.cell, normal, material: h.material })
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

/// The function `met`, for scalar code built together (one per holding of its hits and of the
/// hits drawn: [`holds`]) and its node's own `call` alike: the set into `out`.
#[inline]
pub fn met<O: Set, I: Set, V: VoxelVolume + ?Sized>(
    _: &Node,
    hits: &field::Value<Hit<O>>,
    last: &faces::Value,
    volume: &V,
    _: &field::Value<Hit<I>>,
    out: &mut Vec<Face>,
) {
    for f in last.iter().copied().chain(hits.values.iter().filter_map(face)) {
        if out.iter().any(|g| g.cell == f.cell && g.normal == f.normal) {
            continue;
        }
        let m = volume.material(f.cell);
        let beside = [0, 1, 2].map(|a| f.cell[a] + f.normal[a] as i32);
        if m != 0 && volume.material(beside) == 0 {
            out.push(Face { material: m, ..f });
        }
    }
}
ray_query::holdings!(met<V: VoxelVolume>(node: &Node, hits: &field::Value<Hit<O>>,
    last: &faces::Value, volume: &V, drawn: &field::Value<Hit<I>>, out: &mut Vec<Face>));

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: &field::Value<Hit<S>> = io.input(0);
        let last: &faces::Value = io.input(1);
        let volume: &voxel_volume::Value = io.input(2);
        let mut out: Vec<Face> = vec![];
        let none = field::Field::<Hit<S>> { values: vec![] };
        met(self, hits, last, &**volume, &Arc::new(none), &mut out);
        io.put::<faces::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION),
            faces::port("last"),
            voxel_volume::port("volume"),
            field::parted::<ray_query::Hits>("drawn").reads(ray_query::ORIENTATION),
        ],
        outputs: vec![faces::port("faces")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::AtAny },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("met", Domain::Once)
        }],
        code: vec![("scalar", ray_query::holdings_code!("met", "hits", "drawn"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(answers),
        ..Component::new(
            "Reference: the faces of last and of this frame's hits, each once, each still exposed in the volume.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_in(k, 0)))),
        )
    }
}

/// Known answers, derived by hand: cells A [0,0,0] (1) and B [1,0,0] (2).
fn answers() -> Vec<mr_core::known::Known> {
    use mr_core::known::{Frame, Known, given};
    use voxel_volume::Given;
    let f = |cell, normal, material| Face { cell, normal, material };
    let hit = |cell, n: [f32; 3]| Hit::<Full>::new(1.0, cell, 1).orientation(|| n);
    let volume: voxel_volume::Value = Arc::new(Given { bounds: ([-4; 3], [4; 3]), cells: vec![([0, 0, 0], 1), ([1, 0, 0], 2)] });
    let frame = |hits: Vec<Hit<Full>>, last: Vec<Face>, want: Vec<Face>| Frame {
        inputs: vec![given(Arc::new(field::Field { values: hits })), given(Arc::new(last) as faces::Value), given(volume.clone()), given(Arc::new(field::Field::<Hit<Full>> { values: vec![] }))],
        expect: vec![Some(faces::answers(want))],
    };
    vec![Known {
        name: "faces met joined with last, hidden ones dropped, materials the volume's",
        frames: vec![
            // A's top met twice, B's +x once (its material from the volume, 2), a miss: two faces.
            frame(
                vec![hit([0, 0, 0], [0.0, 1.0, 0.0]), Hit::MISS, hit([1, 0, 0], [1.0, 0.0, 0.0]), hit([0, 0, 0], [0.0, 0.9, 0.1])],
                vec![],
                vec![f([0, 0, 0], [0, 1, 0], 1), f([1, 0, 0], [1, 0, 0], 2)],
            ),
            // Last holds A's +x (hidden by B: dropped) and an empty cell's face (dropped); B's
            // bottom met: it joins A's -z kept from last.
            frame(
                vec![hit([1, 0, 0], [0.0, -1.0, 0.0])],
                vec![f([0, 0, 0], [1, 0, 0], 1), f([3, 3, 3], [0, 1, 0], 1), f([0, 0, 0], [0, 0, -1], 1)],
                vec![f([0, 0, 0], [0, 0, -1], 1), f([1, 0, 0], [0, -1, 0], 2)],
            ),
        ],
    }, Known {
        name: "a hit with no orientation meets nothing, the largest component signed, materials the volume's",
        frames: vec![
            // A hit at B holding no orientation: nothing. A hit at A oriented mostly along -z:
            // A's -z. Last's top of B with material 7: kept with the volume's 2.
            frame(
                vec![Hit::<Full>::new(1.0, [1, 0, 0], 2), hit([0, 0, 0], [-0.2, 0.0, -0.9])],
                vec![f([1, 0, 0], [0, 1, 0], 7)],
                vec![f([1, 0, 0], [0, 1, 0], 2), f([0, 0, 0], [0, 0, -1], 1)],
            ),
        ],
    }]
}
