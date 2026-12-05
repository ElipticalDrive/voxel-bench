//! A walk: steps a ray through a voxel volume's bounds by (x, z) columns only (Amanatides and Woo
//! over the two horizontal axes) and stops at the first non-empty cell. Per column it asks its
//! volume along y over the interval of cells the ray covers inside that column (from the cell it
//! enters the column in to the cell it leaves it in, cut to the bounds), so the steps count
//! columns, not cells. Where its volume offers `empty` (is this whole box empty?), it asks it of
//! the whole interval and then, where the interval is not empty, of the aligned spans of 16, 8,
//! 4 and 2 cells along it, jumping over the empty ones; else its plain code is built, which asks
//! the cells one by one. The cell hit, its distance and its face are those of a walk stepping
//! face by face. Where its volume offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The optional functions of its volume its code chooses by, in the order of its choices
/// ([`Choices`]): choice [`EMPTY`] the code asking `empty`, [`CURSOR`] the code keeping a cursor.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

/// Whether the box `lo..hi` is empty, asked with the cursor where the walk keeps one.
#[inline]
fn is_empty<V: VoxelVolume>(v: &V, cursor: bool, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
    if cursor { v.empty_at(lo, hi, at) } else { v.empty(lo, hi) }
}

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
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        let w = Dda::enter(ray, lo, hi, tmax)?;
        let (t, t_out, mut cell, axis) = (w.t, w.t_out, w.cell, w.axis);
        let (o, d) = (ray.origin, ray.dir);
        let (step, face) = (w.step, |a: usize, f: i32| w.face(a, f));
        // The distance and the axis the ray entered the column across.
        let (mut t_in, mut axis_in) = (t, axis);
        // Each column step leaves the box through an x or z face; at most the sum of their sides.
        let limit = (hi[0] - lo[0] + hi[2] - lo[2]) as usize + 1;
        let mut at = Cursor::default();
        for _ in 0..limit {
            // The column is left across the nearer of its x and z faces (x on a tie).
            let (nx, nz) = (face(0, cell[0] + (step[0] > 0) as i32), face(2, cell[2] + (step[2] > 0) as i32));
            let (t_col, axis_col) = if nx.total_cmp(&nz).is_le() { (nx, 0) } else { (nz, 2) };
            // The cells along y: from the one entered in to the one left in (the y faces
            // crossed before that distance, or as near with the axis lower than the one left
            // across), as the steps would cross them.
            let first = cell[1];
            let last = if d[1] == 0.0 {
                first
            } else {
                let crossed = |f: i32| face(1, f) < t_col || (face(1, f) == t_col && 1 < axis_col);
                let mut y = ((o[1] + d[1] * t_col).floor() as i32).clamp(lo[1] - 1, hi[1]);
                if (y - first) * step[1] < 0 {
                    y = first;
                }
                while y != first && !crossed(y + (step[1] < 0) as i32) {
                    y -= step[1];
                }
                while (lo[1]..hi[1]).contains(&y) && crossed(y + (step[1] > 0) as i32) {
                    y += step[1];
                }
                y
            };
            // The interval within the bounds; the ray leaves them inside the column when not
            // all of it is.
            let within = last.clamp(lo[1], hi[1] - 1);
            let (y_lo, y_hi) = (first.min(within), first.max(within) + 1);
            let column = |a: i32, b: i32| ([cell[0], a, cell[2]], [cell[0] + 1, b, cell[2] + 1]);
            let mut found = None;
            let mut y = first;
            if skip {
                let (clo, chi) = column(y_lo, y_hi);
                if is_empty(&self.0, cursor, clo, chi, &mut at) {
                    y = y_hi;
                }
            }
            'ask: while y >= y_lo && y < y_hi {
                if skip {
                    for shift in [4u32, 3, 2, 1] {
                        let start = lo[1] + (((y - lo[1]) >> shift) << shift);
                        let (s0, s1) = (start.max(y_lo), (start + (1 << shift)).min(y_hi));
                        let (clo, chi) = column(s0, s1);
                        if is_empty(&self.0, cursor, clo, chi, &mut at) {
                            y = if step[1] > 0 { s1 } else { s0 - 1 };
                            continue 'ask;
                        }
                    }
                }
                let at_cell = [cell[0], y, cell[2]];
                let material = if cursor { self.0.material_at(at_cell, &mut at) } else { self.0.material(at_cell) };
                if material != 0 {
                    found = Some((y, material));
                    break;
                }
                y += step[1];
            }
            if let Some((y, material)) = found {
                // The cell entered with the column was entered then; the others across their y face.
                let (t_hit, axis_hit) = if y == first { (t_in, axis_in) } else { (face(1, y + (step[1] < 0) as i32), Some(1)) };
                if t_hit > t_out {
                    return None;
                }
                return Some(Hit::new(t_hit, [cell[0], y, cell[2]], material).orientation(|| {
                    let mut n = [0.0; 3];
                    if let Some(a) = axis_hit {
                        n[a] = -step[a] as f32;
                    }
                    n
                }));
            }
            if last != within || t_col > t_out {
                return None;
            }
            (t_in, axis_in) = (t_col, Some(axis_col));
            cell[axis_col] += step[axis_col];
            if cell[axis_col] < lo[axis_col] || cell[axis_col] >= hi[axis_col] {
                return None;
            }
            cell[1] = last;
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
    var t_in = t;
    var axis_in = axis;
    let columns = (hi.x - lo.x) + (hi.z - lo.z) + 1;
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < columns; i++) {
        let nx = select(3.0e38, (f32(cell.x + select(0, 1, step.x > 0)) - o.x) / d.x, d.x != 0.0);
        let nz = select(3.0e38, (f32(cell.z + select(0, 1, step.z > 0)) - o.z) / d.z, d.z != 0.0);
        var t_col = nx;
        var axis_col = 0;
        if (nz < nx) { t_col = nz; axis_col = 2; }
        let first = cell.y;
        var last = first;
        if (d.y != 0.0) {
            var y = i32(clamp(floor(o.y + d.y * t_col), f32(lo.y - 1), f32(hi.y)));
            if ((y - first) * step.y < 0) { y = first; }
            loop {
                if (y == first) { break; }
                let ty = (f32(y + select(0, 1, step.y < 0)) - o.y) / d.y;
                if (ty < t_col || (ty == t_col && axis_col > 1)) { break; }
                y -= step.y;
            }
            loop {
                if (y < lo.y || y >= hi.y) { break; }
                let ty = (f32(y + select(0, 1, step.y > 0)) - o.y) / d.y;
                if (!(ty < t_col || (ty == t_col && axis_col > 1))) { break; }
                y += step.y;
            }
            last = y;
        }
        let within = clamp(last, lo.y, hi.y - 1);
        let y_lo = min(first, within);
        let y_hi = max(first, within) + 1;
        var y = first;
        var found_y = 0;
        var found_m = 0u;
$if volume.empty
        var whole = false;
$if volume.cursor
        whole = $volume.empty_at(vec3<i32>(cell.x, y_lo, cell.z), vec3<i32>(cell.x + 1, y_hi, cell.z + 1), &at);
$else
        whole = $volume.empty(vec3<i32>(cell.x, y_lo, cell.z), vec3<i32>(cell.x + 1, y_hi, cell.z + 1));
$end
        if (whole) { y = y_hi; }
$end
        loop {
            if (y < y_lo || y >= y_hi) { break; }
$if volume.empty
            var jumped = false;
            for (var s = 4u; s > 0u; s--) {
                let start = lo.y + (((y - lo.y) >> s) << s);
                let s0 = max(start, y_lo);
                let s1 = min(start + i32(1u << s), y_hi);
                var is_empty = false;
$if volume.cursor
                is_empty = $volume.empty_at(vec3<i32>(cell.x, s0, cell.z), vec3<i32>(cell.x + 1, s1, cell.z + 1), &at);
$else
                is_empty = $volume.empty(vec3<i32>(cell.x, s0, cell.z), vec3<i32>(cell.x + 1, s1, cell.z + 1));
$end
                if (is_empty) {
                    y = select(s0 - 1, s1, step.y > 0);
                    jumped = true;
                    break;
                }
            }
            if (jumped) { continue; }
$end
$if volume.cursor
            let mat = $volume.material_at(vec3<i32>(cell.x, y, cell.z), &at);
$else
            let mat = $volume.material(vec3<i32>(cell.x, y, cell.z));
$end
            if (mat != 0u) { found_y = y; found_m = mat; break; }
            y += step.y;
        }
        if (found_m != 0u) {
            var t_hit = t_in;
            var axis_hit = axis_in;
            if (found_y != first) {
                t_hit = (f32(found_y + select(0, 1, step.y < 0)) - o.y) / d.y;
                axis_hit = 1;
            }
            if (t_hit > t1) { return miss; }
            var h: $type.query;
            h.t = t_hit; h.cx = cell.x; h.cy = found_y; h.cz = cell.z; h.material = found_m;
$holds query.orientation
            var n = vec3<f32>(0.0);
            if (axis_hit >= 0) { n[axis_hit] = f32(-step[axis_hit]); }
            h.nx = n.x; h.ny = n.y; h.nz = n.z;
$end
            return h;
        }
        if (last != within || t_col > t1) { return miss; }
        t_in = t_col;
        axis_in = axis_col;
        cell[axis_col] += step[axis_col];
        if (cell[axis_col] < lo[axis_col] || cell[axis_col] >= hi[axis_col]) { return miss; }
        cell.y = last;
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
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; in wgsl, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
        ..Component::new(
            "Steps through the volume's bounds by (x, z) columns to the first non-empty cell, asking the volume along y over the interval the ray covers in each column.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0));
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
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
            let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(volume.clone()).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(volume).cast(&ray, 1000.0);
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
