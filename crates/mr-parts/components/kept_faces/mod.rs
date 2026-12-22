//! A face set kept across frames: the faces this frame's hits meet (a hit's cell and the axis
//! of its orientation, signed) joined with the set given on `last` (wired as the graphs keep a
//! value from the last frame: its output back to `last` by a late edge; no items in the first
//! frame). A face is kept while the volume says it is exposed (its cell solid, the cell its
//! normal points to empty), its material the volume's, and while it was met by a hit, or shown in
//! the hits on `drawn` (wired as the picture drawn the frame before, by a late edge), in one of
//! the last `keep` frames (a count per face, its state; a face met this frame counts none). So a
//! face still drawn stays though discovery, lossy, misses it; one no longer drawn leaves. Given
//! in order: the faces of `last` kept, in their order, then those met anew, in the order of the
//! pixels that first meet them. Each face once.
//!
//! What the component cannot state: that `last` must be its own output of the frame before; that
//! is the graph's edge, not the component's.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    field,
    ray_query::{self, Hit, Orientation, Set},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// A face's place: its cell and normal.
type Key = ([i32; 3], [i8; 3]);

pub struct Node {
    /// The knob `keep`.
    keep: u32,
    /// The parts its hits hold.
    held: u32,
    /// The parts the hits drawn hold.
    drawn_held: u32,
    /// Frames since each face kept was last met.
    unmet: HashMap<Key, u32>,
}

/// The face `hit` meets: its cell, the axis of its orientation signed; none for a miss or a hit
/// holding no orientation.
fn face_met<S: Set>(hit: &Hit<S>) -> Option<Face> {
    let n = hit.part::<Orientation>();
    let a = (0..3).max_by(|&x, &y| n[x].abs().total_cmp(&n[y].abs()).then(y.cmp(&x)))?;
    if hit.material == 0 || n[a] == 0.0 {
        return None;
    }
    let mut normal = [0i8; 3];
    normal[a] = if n[a] > 0.0 { 1 } else { -1 };
    Some(Face { cell: hit.cell, normal, material: hit.material })
}

/// `face` as the volume has it: its material where it is exposed, else none.
pub(crate) fn exposed<V: VoxelVolume + ?Sized>(volume: &V, face: &Face) -> Option<Face> {
    let m = volume.material(face.cell);
    let beside = [0, 1, 2].map(|a| face.cell[a] + face.normal[a] as i32);
    (m != 0 && volume.material(beside) == 0).then_some(Face { material: m, ..*face })
}

/// The set kept from `last` and the faces `hits` meet, `unmet` counted on; the faces `drawn`
/// shows count as met.
pub(crate) fn keeping<S: Set, V: VoxelVolume + ?Sized>(keep: u32, unmet: &mut HashMap<Key, u32>, hits: &[Hit<S>], drawn: &HashSet<Key>, last: &[Face], volume: &V) -> Vec<Face> {
    let met: Vec<Face> = hits.iter().filter_map(face_met).collect();
    let mut now: HashSet<Key> = met.iter().map(|f| (f.cell, f.normal)).collect();
    now.extend(drawn);
    let mut seen = HashSet::new();
    let mut out = vec![];
    let mut counts = HashMap::new();
    for f in last.iter().chain(&met) {
        let key = (f.cell, f.normal);
        if !seen.insert(key) {
            continue;
        }
        let n = if now.contains(&key) { 0 } else { unmet.get(&key).map_or(1, |n| n + 1) };
        if n > keep {
            continue;
        }
        if let Some(f) = exposed(volume, f) {
            counts.insert(key, n);
            out.push(f);
        }
    }
    *unmet = counts;
    out
}

/// The function `kept`, for scalar code built together (one per holding of its hits and of the
/// hits drawn: [`holds`]) and its node's own `call` alike: the set into `out`, the volume
/// compiled in where the build gives it as its provider's own value.
#[inline]
pub fn kept<O: Set, I: Set, V: VoxelVolume + ?Sized>(
    node: &mut Node,
    hits: &field::Value<Hit<O>>,
    last: &faces::Value,
    volume: &V,
    drawn: &field::Value<Hit<I>>,
    out: &mut Vec<Face>,
) {
    let drawn: HashSet<Key> = drawn.values.iter().filter_map(face_met).map(|f| (f.cell, f.normal)).collect();
    out.extend(keeping(node.keep, &mut node.unmet, &hits.values, &drawn, last, volume));
}
ray_query::holdings!(kept<V: VoxelVolume>(node: &mut Node, hits: &field::Value<Hit<O>>,
    last: &faces::Value, volume: &V, drawn: &field::Value<Hit<I>>, out: &mut Vec<Face>));

impl Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: &field::Value<Hit<S>> = io.input(0);
        let last: &faces::Value = io.input(1);
        let volume: &voxel_volume::Value = io.input(2);
        let drawn = ray_query::pick(self.drawn_held, Drawn(io.value(3).expect("drawn bound")));
        let out = keeping(self.keep, &mut self.unmet, &hits.values, &drawn, last, &**volume);
        io.put::<faces::Value>(0, Arc::new(out));
    }
}

/// The faces a field of hits holding the set it is made with meets.
struct Drawn<'a>(&'a mr_core::Value);

impl mr_core::PickParts for Drawn<'_> {
    type Out = HashSet<Key>;
    fn make<W: Set>(self) -> HashSet<Key> {
        let hits = self.0.downcast_ref::<field::Value<Hit<W>>>().expect("hits of the parts said");
        hits.values.iter().filter_map(face_met).map(|f| (f.cell, f.normal)).collect()
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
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
        knobs: vec![KnobDecl { name: "keep", default: 8.0, doc: "frames a face stays without a hit meeting it", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::AtAny },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtAny },
                Read::State,
            ],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("kept", Domain::Once)
        }],
        code: vec![("scalar", ray_query::holdings_code!("kept", "hits", "drawn"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The faces this frame's hits meet joined with last frame's set, each kept while exposed and met or drawn within `keep` frames.",
            mr_core::node_maker(|k| Box::new(Node { keep: k.get("keep") as u32, held: ray_query::held_in(k, 0), drawn_held: ray_query::held_in(k, 3), unmet: HashMap::new() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{ray_query::Full, voxel_volume::Given};

    fn hit(cell: [i32; 3], n: [f32; 3]) -> Hit<Full> {
        Hit::<Full>::new(1.0, cell, 1).orientation(|| n)
    }

    fn face(cell: [i32; 3], normal: [i8; 3], material: u16) -> Face {
        Face { cell, normal, material }
    }

    /// Known answers: faces met join the set once each, in order; a face met no more stays
    /// `keep` frames, then leaves; one no longer exposed leaves at once; materials follow the
    /// volume.
    #[test]
    fn met_faces_join_and_unmet_ones_leave_after_keep_frames() {
        let mut volume = Given { bounds: ([-4; 3], [4; 3]), cells: vec![([0, 0, 0], 1), ([1, 0, 0], 2)] };
        let up = face([0, 0, 0], [0, 1, 0], 1);
        let side = face([1, 0, 0], [1, 0, 0], 2);
        let mut unmet = HashMap::new();
        let none = HashSet::new();
        let hits = [hit([0, 0, 0], [0.0, 1.0, 0.0]), Hit::MISS, hit([1, 0, 0], [1.0, 0.0, 0.0]), hit([0, 0, 0], [0.0, 1.0, 0.0])];
        let set = keeping(2, &mut unmet, &hits, &none, &[], &volume);
        assert_eq!(set, vec![up, side]);
        // Only `side` met from now on: `up` stays two frames, then leaves.
        let only = [hit([1, 0, 0], [1.0, 0.0, 0.0])];
        let set = keeping(2, &mut unmet, &only, &none, &set, &volume);
        assert_eq!(set, vec![up, side]);
        let set = keeping(2, &mut unmet, &only, &none, &set, &volume);
        assert_eq!(set, vec![up, side]);
        let set = keeping(2, &mut unmet, &only, &none, &set, &volume);
        assert_eq!(set, vec![side]);
        // `side` hidden by a new cell: gone though met; `up` met again with its new material.
        volume.cells = vec![([0, 0, 0], 3), ([1, 0, 0], 2), ([2, 0, 0], 1)];
        let set = keeping(2, &mut unmet, &[only[0], hits[0]], &none, &set, &volume);
        assert_eq!(set, vec![face([0, 0, 0], [0, 1, 0], 3)]);
        // A face drawn counts as met: `side` (exposed again) stays past `keep` while drawn.
        volume.cells = vec![([0, 0, 0], 1), ([1, 0, 0], 2)];
        let drawn: HashSet<Key> = [(side.cell, side.normal)].into();
        let mut set = keeping(2, &mut unmet, &[only[0]], &none, &[], &volume);
        for _ in 0..5 {
            set = keeping::<Full, _>(2, &mut unmet, &[], &drawn, &set, &volume);
        }
        assert_eq!(set, vec![side]);
        // A hit holding no orientation, or a miss, meets nothing.
        assert_eq!(face_met(&Hit::<Full>::new(1.0, [0; 3], 1)), None);
        assert_eq!(face_met(&Hit::<Full>::MISS), None);
    }
}
