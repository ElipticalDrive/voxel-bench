//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell, choosing the axis of each step with no branch: the
//! distances to the three faces are compared into masks (the lowest axis on a tie, as a branching
//! walk chooses) and the cell, the distance and the face crossed are selected or multiplied by
//! them. It never asks the volume's empty-cube function; where its volume offers a cursor, the
//! walk keeps it from one lookup to the next. It visits exactly the cells of the plain walk.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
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
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (mut t, t_out, mut cell, axis) = entry(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let mut normal = [0i8; 3];
        if let Some(a) = axis {
            normal[a] = -step[a] as i8;
        }
        // Each step leaves the box through one face; at most the sum of its sides.
        let limit = (0..3).map(|a| (hi[a] - lo[a]) as usize).sum::<usize>() + 1;
        let mut at = Cursor::default();
        for _ in 0..limit {
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(t, cell, material).orientation(|| normal.map(f32::from)));
            }
            // The distance to each face this cell is left through, computed afresh (no drift).
            let n = [0, 1, 2].map(|a| if d[a] == 0.0 { f32::INFINITY } else { ((cell[a] + (step[a] > 0) as i32) as f32 - o[a]) / d[a] });
            // The masks: the axis of the nearest face, the lowest of those as near.
            let x = (n[0] <= n[1]) & (n[0] <= n[2]);
            let y = !x & (n[1] <= n[2]);
            let z = !x & !y;
            let mask = [x as i32, y as i32, z as i32];
            t = n[y as usize + 2 * z as usize];
            for a in 0..3 {
                cell[a] += step[a] * mask[a];
                normal[a] = (-step[a] * mask[a]) as i8;
            }
            if t > t_out || (0..3).any(|a| cell[a] < lo[a] || cell[a] >= hi[a]) {
                return None;
            }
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
        let n = select(vec3<f32>(3.0e38), (vec3<f32>(cell + select(vec3<i32>(0), vec3<i32>(1), step > vec3<i32>(0))) - o) / d, d != vec3<f32>(0.0));
        let x = (n.x <= n.y) & (n.x <= n.z);
        let y = !x & (n.y <= n.z);
        let z = !x & !y;
        let mask = vec3<i32>(i32(x), i32(y), i32(z));
        t = select(select(n.x, n.y, y), n.z, z);
        cell += step * mask;
$holds query.orientation
        normal = -step * mask;
$end
        if (t > t1 || any(cell < lo) || any(cell >= hi)) { return miss; }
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
        inputs: vec![CHOICES.iter().fold(voxel_volume::port("volume"), |p, c| p.chooses(c))],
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
            "Steps through the volume's bounds to the first non-empty cell, choosing the axis of each step by comparison masks, with no branch.",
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
    use crate::edges::ray_query::{Contact, Full, Orientation, nearest_cell_in};
    use std::sync::Arc;

    /// Rays from in and around the bounds `[0, 4)` per axis, some along an axis or a face, hit
    /// each cell by both walks (with a cursor and without) as the reference's stepping does: the
    /// same distance, cell, material and face, bit for bit.
    #[test]
    fn it_hits_what_the_reference_steps_to() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as u32
        };
        let cells: Vec<([i32; 3], u16)> = (0..64).filter(|_| next() % 5 == 0).map(|i| ([i % 4, i / 4 % 4, i / 16], 1 + i as u16 % 3)).collect();
        let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([0; 3], [4; 3]), cells: cells.clone() });
        let plain = Walk::<_, Off<No>>::over(volume.clone());
        let cursor = Walk::<_, mr_core::On<No>>::over(volume);
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.material, h.part::<Orientation>().map(f32::to_bits)));
        let (mut hits, n) = (0, 4000);
        for k in 0..n {
            // Coordinates on a grid of quarters, so rays start on faces and edges too.
            let mut v = || (next() % 33) as f32 / 4.0 - 2.0;
            let origin = [v(), v(), v()];
            let mut dir = [v(), v(), v()];
            if k % 4 == 0 {
                dir[k / 4 % 3] = 0.0;
            }
            if dir == [0.0; 3] {
                continue;
            }
            let ray = Ray { origin, dir };
            let want = bits(nearest_cell_in::<Full>(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() }));
            assert_eq!(bits(plain.cast(&ray, 1000.0)), want, "{ray:?}");
            assert_eq!(bits(cursor.cast(&ray, 1000.0)), want, "{ray:?}, keeping a cursor");
            hits += usize::from(want.is_some());
        }
        assert!(hits > n / 10 && hits < n * 9 / 10, "{hits} hits of {n}");
    }
}
