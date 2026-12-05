//! A walk: steps a ray cell by cell through a voxel volume's bounds and stops at the first
//! non-empty cell, keeping no incremental state: at each step the box of the current cell is
//! intersected with the ray by the slab method (the distance to the far face of each axis, the
//! least the exit, the lowest axis on a tie), and the ray re-enters at the exit point: the next
//! cell is the one across the exit face, on the other axes the cell holding the exit point
//! (within the cell and its neighbour), never found by nudging the point by an epsilon. Where
//! the ray leaves the cell through an edge or a corner (two distances equal) the exit point
//! holds the diagonal cell and the zero-length cells between are not visited; so it scores 100 %
//! except where such a tie decides. It never asks `empty`; where its volume offers a cursor, the
//! walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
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

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let cursor = const { is_on::<C>(CURSOR) };
        let (lo, hi) = self.1;
        let w = Dda::enter(ray, lo, hi, tmax)?;
        let (mut t, t_out, mut cell) = (w.t, w.t_out, w.cell);
        let (o, d) = (ray.origin, ray.dir);
        let (step, mut normal, limit) = (w.step, w.normal(), w.limit());
        let mut at = Cursor::default();
        for _ in 0..limit {
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(t, cell, material).orientation(|| normal.map(f32::from)));
            }
            // The slabs: the distance to the far face of the cell's box on each axis; the exit
            // is the nearest, the lowest axis on a tie.
            let far = |a: usize| w.face(a, cell[a] + (step[a] > 0) as i32);
            let a = (0..3).min_by(|&x, &y| far(x).total_cmp(&far(y))).unwrap();
            t = far(a);
            if t > t_out || t.is_infinite() {
                return None;
            }
            // The cell re-entered: across the exit face, else the one holding the exit point.
            let at_exit = [0, 1, 2].map(|b| (o[b] + d[b] * t).floor() as i32);
            for b in 0..3 {
                let (near, past) = (cell[b], cell[b] + step[b]);
                cell[b] = if b == a { past } else { at_exit[b].clamp(near.min(past), near.max(past)) };
            }
            if (0..3).any(|b| cell[b] < lo[b] || cell[b] >= hi[b]) {
                return None;
            }
            normal = [0; 3];
            normal[a] = -step[a] as i8;
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    let lo = $volume.bounds_min();
    let hi = $volume.bounds_max();
    let w = volume_dda_enter(ray, lo, hi, tmax);
    if (!w.inside) { return miss; }
    let o = ray.origin;
    let d = ray.dir;
    let t0 = w.t;
    let t1 = w.t_out;
    var t = t0;
    let axis = w.axis;
    let step = w.step;
    var cell = w.cell;
$holds query.orientation
    var normal = volume_dda_normal(w);
$end
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.cursor
        let mat = $volume.material_at(cell, &at);
$else
        let mat = $volume.material(cell);
$end
        if (mat != 0u) {
            var h: $type.query;
            h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = mat;
$holds query.orientation
            h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
            return h;
        }
        var a = -1;
        var ta = 0.0;
        for (var x = 0; x < 3; x++) {
            if (d[x] != 0.0) {
                let n = (f32(cell[x] + select(0, 1, step[x] > 0)) - o[x]) / d[x];
                if (a < 0 || n < ta) { a = x; ta = n; }
            }
        }
        if (a < 0) { return miss; }
        t = ta;
        if (t > t1) { return miss; }
        let exit_point = o + d * t;
        let across = cell + step;
        for (var b = 0; b < 3; b++) {
            let near = cell[b];
            let past = across[b];
            let inside = clamp(i32(floor(exit_point[b])), min(near, past), max(near, past));
            cell[b] = select(inside, past, b == a);
        }
        if (any(cell < lo) || any(cell >= hi)) { return miss; }
$holds query.orientation
        normal = vec3<i32>(0);
        normal[a] = -step[a];
$end
    }
    return miss;
}
";

/// The node; its fields: the parts its query's hits hold ([`ray_query::held_out`]).
pub struct Node<C>(u32, PhantomData<C>);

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
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its fields: the parts its query's hits hold.
struct Make(u32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, PhantomData))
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
        ..Component::new(
            "Steps through the volume's bounds to the first non-empty cell, intersecting each cell's box by the slab method and re-entering at the exit point, with no state carried between steps.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0));
                mr_core::pick::<Off<No>, _, 1>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, Rules, nearest_cell_in};
    use std::sync::Arc;

    /// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that
    /// faces are met at once), against cells of a volume with bounds `[-1, 5)`: the hits of
    /// the walk, with and without the volume's empty-cube function, against the reference's
    /// stepping, bit by bit; the count of those that differ.
    fn differing() -> (usize, Option<String>) {
        let mut seed = 12345u64;
        let mut random = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as u32 % 1000) as f32 / 1000.0
        };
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
            let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, rules);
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

    /// Its hits are the reference's, bit by bit, rays meeting faces at once among them, but for the ties it skips (at most 3 % of these rays).
    #[test]
    fn it_hits_what_the_references_stepping_hits() {
        let (bad, first) = differing();
        assert!(bad <= 90, "{bad} differ, the first {first:?}");
    }
}
