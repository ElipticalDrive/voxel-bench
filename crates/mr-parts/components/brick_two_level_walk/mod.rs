//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell, in two levels. Over the bounds it lays bricks of `size`
//! cells a side (the knob `size`, 8, aligned from the bounds' lowest cell). Where its volume
//! offers `empty` (is this whole box empty?), each brick the ray enters is asked once, as the
//! walk first stands in it: an empty one is stepped over by one outer step to the face the ray
//! leaves it through (crossing the same faces at the same distances as the cell steps would),
//! the others are walked by the inner cell steps; else its plain code is built, the cell steps
//! alone. It hits exactly what the plain walk hits. Where its volume offers a cursor, the walk
//! keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, KnobDecl, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// Where a ray enters the box `[lo, hi)` within `[0, tmax]`: `(t_in, t_out, axis entered)`, the
/// axis `None` when it starts inside (each axis `[lo, hi)`: from `hi` a ray going down enters
/// across it at once), of axes entered at once the highest (crossed last).
fn enter(ray: &Ray, lo: [f32; 3], hi: [f32; 3], tmax: f32) -> Option<(f32, f32, Option<usize>)> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        let (o, d) = (ray.origin[a], ray.dir[a]);
        let (before, past) = if d > 0.0 { (o < lo[a], o >= hi[a]) } else { (o >= hi[a], o < lo[a]) };
        if past || (d == 0.0 && before) {
            return None;
        }
        if d == 0.0 {
            continue;
        }
        let (near, far) = if d > 0.0 { (lo[a], hi[a]) } else { (hi[a], lo[a]) };
        let (near, far) = ((near - o) / d, (far - o) / d);
        if before && near >= t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    (t0 <= t1).then_some((t0, t1, axis))
}

/// Where the walk of a ray through the box `[lo, hi)` begins: `(t, t_out, cell, axis entered)`:
/// the cell entered is, on every axis but the one entered across, the one reached by the faces
/// crossed before it (nearer, or as near and the axis lower), found from the point of entry.
fn entry(ray: &Ray, lo: [i32; 3], hi: [i32; 3], tmax: f32) -> Option<(f32, f32, [i32; 3], Option<usize>)> {
    let (t, t_out, axis) = enter(ray, lo.map(|v| v as f32), hi.map(|v| v as f32), tmax)?;
    let (o, d) = (ray.origin, ray.dir);
    let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
    let face = |a: usize, f: i32| if d[a] == 0.0 { f32::INFINITY } else { (f as f32 - o[a]) / d[a] };
    let mut cell = [0; 3];
    for a in 0..3 {
        let first = if step[a] > 0 { (o[a].floor() as i32).max(lo[a]) } else { (o[a].floor() as i32).min(hi[a] - 1) };
        cell[a] = first;
        let Some(e) = axis.filter(|&e| e != a && d[a] != 0.0) else { continue };
        let crossed = |f: i32| face(a, f) < t || (face(a, f) == t && a < e);
        cell[a] = ((o[a] + d[a] * t).floor() as i32).clamp(lo[a], hi[a] - 1);
        if (cell[a] - first) * step[a] < 0 {
            cell[a] = first;
        }
        while cell[a] != first && !crossed(cell[a] + (step[a] < 0) as i32) {
            cell[a] -= step[a];
        }
        while (lo[a]..hi[a]).contains(&cell[a]) && crossed(cell[a] + (step[a] > 0) as i32) {
            cell[a] += step[a];
        }
        if cell[a] < lo[a] || cell[a] >= hi[a] {
            return None;
        }
    }
    Some((t, t_out, cell, axis))
}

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
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), i32, PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V, size: i32) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, size, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (mut t, t_out, mut cell, axis) = entry(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        // The distance to face `f` of axis `a` (where a cell index changes), as each step
        // computes it.
        let face = |a: usize, f: i32| if d[a] == 0.0 { f32::INFINITY } else { (f as f32 - o[a]) / d[a] };
        let mut normal = [0i8; 3];
        if let Some(a) = axis {
            normal[a] = -step[a] as i8;
        }
        // Each step leaves the box through one face; at most the sum of its sides.
        let limit = (0..3).map(|a| (hi[a] - lo[a]) as usize).sum::<usize>() + 1;
        let size = self.2.max(1);
        // The brick last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..limit {
            if skip {
                let origin = [0, 1, 2].map(|a| (cell[a] - lo[a]) / size);
                let mut found = None;
                if origin != asked {
                    asked = origin;
                    let clo = [0, 1, 2].map(|a| lo[a] + origin[a] * size);
                    let chi = [0, 1, 2].map(|a| (clo[a] + size).min(hi[a]));
                    if is_empty(&self.0, cursor, clo, chi, &mut at) {
                        found = Some((clo, chi));
                    }
                }
                if let Some((clo, chi)) = found {
                    // Per axis the face crossed on leaving the cube or the bounds; the first
                    // crossed (the lowest axis on a tie, as each step chooses) ends the jump.
                    let stop = [0, 1, 2].map(|a| if step[a] > 0 { chi[a].min(hi[a]) } else { clo[a].max(lo[a]) });
                    let a = (0..3).min_by(|&x, &y| face(x, stop[x]).total_cmp(&face(y, stop[y]))).unwrap();
                    t = face(a, stop[a]);
                    // Every other axis crosses the faces the steps would cross before.
                    for x in (0..3).filter(|&x| x != a) {
                        loop {
                            let f = cell[x] + (step[x] > 0) as i32;
                            let tx = face(x, f);
                            if f == stop[x] || !(tx < t || (tx == t && x < a)) {
                                break;
                            }
                            cell[x] += step[x];
                        }
                    }
                    cell[a] = if step[a] > 0 { stop[a] } else { stop[a] - 1 };
                    if t > t_out || cell[a] < lo[a] || cell[a] >= hi[a] {
                        return None;
                    }
                    normal = [0; 3];
                    normal[a] = -step[a] as i8;
                    continue;
                }
            }
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(t, cell, material).orientation(|| normal.map(f32::from)));
            }
            // The distance to each face this cell is left through, computed afresh (no drift).
            let next = |a: usize| if d[a] == 0.0 { f32::INFINITY } else { ((cell[a] + (step[a] > 0) as i32) as f32 - o[a]) / d[a] };
            let a = (0..3).min_by(|&x, &y| next(x).total_cmp(&next(y))).unwrap();
            t = next(a);
            cell[a] += step[a];
            if t > t_out || cell[a] < lo[a] || cell[a] >= hi[a] {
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
    if (any(hi <= lo)) { return miss; }
    let lof = vec3<f32>(lo);
    let hif = vec3<f32>(hi);
    let o = ray.origin;
    let d = ray.dir;
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        let under = o[a] < lof[a];
        let over = o[a] >= hif[a];
        if (select(under, over, d[a] > 0.0) || (d[a] == 0.0 && over)) { return miss; }
        if (d[a] == 0.0) { continue; }
        let near = (select(hif[a], lof[a], d[a] > 0.0) - o[a]) / d[a];
        let far = (select(lof[a], hif[a], d[a] > 0.0) - o[a]) / d[a];
        if (select(over, under, d[a] > 0.0) && near >= t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return miss; }
    var t = t0;
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    var cell: vec3<i32>;
    for (var a = 0; a < 3; a++) {
        let at = i32(floor(o[a]));
        let first = select(min(at, hi[a] - 1), max(at, lo[a]), step[a] > 0);
        cell[a] = first;
        if (axis == a || axis < 0 || d[a] == 0.0) { continue; }
        cell[a] = clamp(i32(floor(o[a] + d[a] * t)), lo[a], hi[a] - 1);
        if ((cell[a] - first) * step[a] < 0) { cell[a] = first; }
        loop {
            if (cell[a] == first) { break; }
            let tx = (f32(cell[a] + select(1, 0, step[a] > 0)) - o[a]) / d[a];
            if (tx < t || (tx == t && a < axis)) { break; }
            cell[a] -= step[a];
        }
        loop {
            let tx = (f32(cell[a] + select(0, 1, step[a] > 0)) - o[a]) / d[a];
            if (!(tx < t || (tx == t && a < axis))) { break; }
            cell[a] += step[a];
            if (cell[a] < lo[a] || cell[a] >= hi[a]) { return miss; }
        }
    }
$holds query.orientation
    var normal = vec3<i32>(0);
    if (axis >= 0) { normal[axis] = -step[axis]; }
$end
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.empty
    let size = max(i32($knob.size), 1);
    var asked = vec3<i32>(-2147483647 - 1);
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        let origin = (cell - lo) / vec3<i32>(size);
        if (any(origin != asked)) {
            asked = origin;
            clo = lo + origin * size;
            chi = min(clo + vec3<i32>(size), hi);
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(clo, chi, &at);
$else
            is_empty = $volume.empty(clo, chi);
$end
            found = is_empty;
        }
        if (found) {
            var stop: vec3<i32>;
            var a = -1;
            var ta = 0.0;
            for (var x = 0; x < 3; x++) {
                stop[x] = select(max(clo[x], lo[x]), min(chi[x], hi[x]), step[x] > 0);
                if (d[x] != 0.0) {
                    let n = (f32(stop[x]) - o[x]) / d[x];
                    if (a < 0 || n < ta) { a = x; ta = n; }
                }
            }
            t = ta;
            for (var x = 0; x < 3; x++) {
                if (x == a || d[x] == 0.0) { continue; }
                loop {
                    let f = cell[x] + select(0, 1, step[x] > 0);
                    let tx = (f32(f) - o[x]) / d[x];
                    if (f == stop[x] || !(tx < t || (tx == t && x < a))) { break; }
                    cell[x] += step[x];
                }
            }
            cell[a] = select(stop[a] - 1, stop[a], step[a] > 0);
            if (t > t1 || cell[a] < lo[a] || cell[a] >= hi[a]) { return miss; }
$holds query.orientation
            normal = vec3<i32>(0);
            normal[a] = -step[a];
$end
            continue;
        }
$end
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
        var best = -1;
        var bt = 0.0;
        for (var a = 0; a < 3; a++) {
            if (d[a] != 0.0) {
                let n = (f32(cell[a] + select(0, 1, step[a] > 0)) - o[a]) / d[a];
                if (best < 0 || n < bt) { best = a; bt = n; }
            }
        }
        t = bt;
        cell[best] += step[best];
        if (t > t1 || cell[best] < lo[best] || cell[best] >= hi[best]) { return miss; }
$holds query.orientation
        normal = vec3<i32>(0);
        normal[best] = -step[best];
$end
    }
    return miss;
}
";

/// The node; its fields: the parts its query's hits hold ([`ray_query::held_out`]), the size of a brick.
pub struct Node<C>(u32, i32, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, node: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume, node.1)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its fields: the parts its query's hits hold, the size.
struct Make(u32, i32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![CHOICES.iter().fold(voxel_volume::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "size",
            default: 8.0,
            doc: "the side of a brick, in cells (at least 1)",
            ..Default::default()
        }],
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
            "Steps through the volume's bounds to the first non-empty cell in two levels: bricks of a knob's size, the empty ones stepped over by the volume's empty-cube function, the others by cells.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0), k.get("size") as i32);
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
            let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(volume.clone(), 3).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(volume, 3).cast(&ray, 1000.0);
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
