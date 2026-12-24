//! A walk: steps a ray cell by cell through a voxel volume's bounds and stops at the first
//! non-empty cell, keeping no incremental state: at each step the box of the current cell is
//! intersected with the ray by the slab method (the distance to the far face of each axis, the
//! least the exit, the lowest axis on a tie), and the ray re-enters at the exit point: the next
//! cell is the one across the exit face, on the other axes the cell holding the exit point
//! (within the cell and its neighbour), never found by nudging the point by an epsilon. Where
//! the ray leaves the cell through an edge or a corner (two distances equal) it crosses one face
//! at a time, the lowest axis first, so the cells between that the ray is in for no length are
//! visited, as a walk stepping face by face visits them (the exit point alone would hold the
//! diagonal cell, passing a cell the ray touches). It never asks `empty`; where its volume offers
//! a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Finds, Hit, Members, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The optional function of its volume its code chooses by ([`Choices`]): choice [`CURSOR`] the
/// code keeping a cursor.
const CHOICES: [&str; 1] = ["cursor"];
const CURSOR: u32 = 0;

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices> Finds for Walk<V, C> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let cursor = const { is_on::<C>(CURSOR) };
        let (lo, hi) = self.1;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            let cell = w.cell;
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::of(none, w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            // The slabs: the distance to the far face of the cell's box on each axis; the exit
            // is the nearest, the lowest axis on a tie.
            let (a, t) = w.exit();
            if t > w.t_out || t.is_infinite() {
                return None;
            }
            // The cell re-entered: across the exit face; on an axis whose face is as near, the
            // same cell (that face is crossed next, at the same distance); else the one holding
            // the exit point.
            let (faces, at_exit) = (w.exits(), [0, 1, 2].map(|b| (o[b] + d[b] * t).floor() as i32));
            for b in 0..3 {
                let (near, past) = (cell[b], cell[b] + w.step[b]);
                let held = at_exit[b].clamp(near.min(past), near.max(past));
                w.cell[b] = if b == a { past } else if faces[b] == t { near } else { held };
            }
            (w.t, w.axis) = (t, Some(a));
            if (0..3).any(|b| w.cell[b] < lo[b] || w.cell[b] >= hi[b]) {
                return None;
            }
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = concat!(
    crate::edges::voxel_volume::stepping::hit_wgsl!(),
    "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var w = volume_dda_enter(ray, $volume.bounds_min(), $volume.bounds_max(), tmax);
    if (!w.inside) { return miss; }
    let o = ray.origin;
    let d = ray.dir;
    let limit = volume_dda_limit(w);
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.cursor
        let mat = $volume.material_at(w.cell, &at);
$else
        let mat = $volume.material(w.cell);
$end
        if (mat != 0u) {
            return $self.hit(w, mat);
        }
        let e = volume_dda_exit(w, ray);
        if (e.axis < 0 || e.t > w.t_out) { return miss; }
        let exit_point = o + d * e.t;
        let across = w.cell + w.step;
        for (var b = 0; b < 3; b++) {
            let near = w.cell[b];
            let past = across[b];
            let inside = floor_within(exit_point[b], min(near, past), max(near, past));
            // A face as near as the exit's is crossed next, at the same distance.
            let face = (f32(near + select(0, 1, w.step[b] > 0)) - o[b]) / d[b];
            let tied = d[b] != 0.0 && face == e.t;
            w.cell[b] = select(select(inside, near, tied), past, b == e.axis);
        }
        w.t = e.t;
        w.axis = e.axis;
        if (any(w.cell < w.lo) || any(w.cell >= w.hi)) { return miss; }
    }
    return miss;
}
"
);

/// The node, of the choices `C`.
pub struct Node<C>(PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, node: &Node<C>, volume: V) -> Walk<V, C> {
    let _ = node;
    Walk::over(volume)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given.
struct Make;

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![CHOICES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", SCALAR)],
        meta: &[("is", "technique")],
        // It visits the cells of a walk stepping face by face; in wgsl, of faces met at once,
        // the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
        ..Component::new(
            "Steps through the volume's bounds to the first non-empty cell, intersecting each cell's box by the slab method and re-entering at the exit point, with no state carried between steps.",
            mr_core::node_maker(|k| {
                let made = Make;
                mr_core::pick::<Off<No>, _, 1>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::ray_query::{RayQuery, Set};
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, Rules, nearest_cell_in};
    use std::sync::Arc;

    /// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that
    /// faces are met at once), against cells of a volume with bounds `[-1, 5)`: the hits of
    /// the walk, with and without the volume's empty-cube function, against the reference's
    /// stepping, bit by bit; the count of those that differ.
    fn differing() -> (usize, Option<String>) {
        let mut seed = 12345u64;
        let mut random = move || mr_seeded::below(&mut seed, 1000) as f32 / 1000.0;
        let (mut bad, mut first) = (0, None);
        for k in 0..3000 {
            let mut cells: Vec<([i32; 3], u16)> = (0..40).map(|_| ([0; 3].map(|_| (random() * 6.0) as i32 - 1), 1)).collect();
            cells.sort_by_key(|c| (c.0[2], c.0[1], c.0[0]));
            cells.dedup_by_key(|c| c.0);
            let snap = |v: f32| if k % 3 == 0 { (v * 4.0).round() / 4.0 } else { v };
            let origin = [0; 3].map(|_| snap(random() * 12.0 - 3.0));
            let dir = [0; 3].map(|_| snap(random() * 2.0 - 1.0));
            let ray = Ray { origin, dir };
            let rules = Rules { contact: Contact::Step, ..Rules::default() };
            let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
            let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells });
            let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
            let plain: Option<Hit<Full>> = Walk::<_, Off<No>>::over(volume.clone()).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<No>>::over(volume).cast(&ray, 1000.0);
            for got in [plain, skipping] {
                if bits(got) != bits(want) {
                    bad += 1;
                    first.get_or_insert_with(|| format!("{ray:?}: got {:?}, want {:?}", bits(got), bits(want)));
                }
            }
        }
        (bad, first)
    }

    /// Its hits are the reference's, bit by bit, rays meeting faces at once among them.
    #[test]
    fn it_hits_what_the_references_stepping_hits() {
        let (bad, first) = differing();
        assert_eq!(bad, 0, "the first {first:?}");
    }
}
