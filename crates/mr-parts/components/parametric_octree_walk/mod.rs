//! A walk: traverses an implicit octree over a voxel volume's bounds by the parametric method of
//! Revelles et al. and stops at the first non-empty cell. The octree is the smallest cube from
//! the bounds' lowest cell holding them, halved down to cells. For each node the distances at
//! which the ray enters and leaves it on each axis (t0, t1) and crosses its middle planes (tm)
//! choose, by the planes the ray enters across, the first child, and by the nearest plane left,
//! the next sibling (the nodes numbered with the ray going up on every axis: where it goes down,
//! the children are taken in the reverse order along that axis, which is the mirror of the
//! method, the distances computed from the real cell faces). A recursion's frames are an array.
//! Where its volume offers `empty` (is this whole box empty?), a node is skipped when it is
//! empty, else it is descended to the cells; a node outside the bounds is skipped. Distances
//! are those of the faces, so the cell hit and its distance are those of a walk stepping face by
//! face; of faces met at once (an edge or a corner) the order of the nodes may differ from the
//! step's, so it scores below 100 % where such a tie decides. Where its volume offers a cursor,
//! the walk keeps it from one lookup to the next.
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

/// The child a ray enters first, from the distances it enters the node at (`t0`) and crosses
/// its middle planes at (`tm`); the bit of an axis is 4 for x, 2 for y and 1 for z.
fn first_node(t0: [f32; 3], tm: [f32; 3]) -> u32 {
    let mut child = 0;
    if t0[0] > t0[1] && t0[0] > t0[2] {
        child |= ((tm[1] < t0[0]) as u32 * 2) | (tm[2] < t0[0]) as u32;
    } else if t0[1] > t0[2] {
        child |= ((tm[0] < t0[1]) as u32 * 4) | (tm[2] < t0[1]) as u32;
    } else {
        child |= ((tm[0] < t0[2]) as u32 * 4) | ((tm[1] < t0[2]) as u32 * 2);
    }
    child
}

/// The child after `child`: across the nearest of its far planes (the middle plane of an axis
/// the ray is still on the near side of, else the node's exit, the lowest axis on a tie), or 8
/// where that leaves the node.
fn next_node(child: u32, tm: [f32; 3], t1: [f32; 3]) -> u32 {
    let far = |a: usize| if child & (4 >> a) == 0 { tm[a] } else { t1[a] };
    let mut best = 0;
    for a in 1..3 {
        if far(a) < far(best) {
            best = a;
        }
    }
    if child & (4 >> best) == 0 { child | (4 >> best) } else { 8 }
}

/// The deepest tree: a cube of 2^31 cells.
const DEPTH: usize = 32;
/// At most this many nodes of a ray.
const MOST: u32 = 1 << 20;

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (t_in, t_out, start, axis) = entry(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        // The way the ray goes on each axis, along which the nodes' children are taken (an
        // axis it does not move on is taken as up).
        let sg = d.map(|v| if v < 0.0 { -1 } else { 1 });
        // The root: the smallest cube from the lowest cell holding the bounds (a node of level
        // `l` is `1 << l` cells a side).
        let extent = (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(1) as u32;
        let root = (1..30usize).find(|&l| 1u32 << l >= extent).unwrap_or(30);
        // The distances of the node of level `l` whose corner nearest along the ray is `near`:
        // where it is entered, left and crossed in the middle on each axis. An axis the ray
        // does not move on is entered and left at no distance, its middle plane before or
        // behind it as the ray's cell is in the near half or not.
        let times = |near: [i32; 3], l: usize| {
            let (size, half) = (1i32 << l, (1i32 << l) >> 1);
            let (mut t0, mut t1, mut tm) = ([0.0f32; 3], [0.0f32; 3], [0.0f32; 3]);
            for a in 0..3 {
                if d[a] == 0.0 {
                    (t0[a], t1[a]) = (f32::NEG_INFINITY, f32::INFINITY);
                    tm[a] = if o[a] < (near[a] + half) as f32 { f32::INFINITY } else { f32::NEG_INFINITY };
                } else {
                    let at = |f: i32| (f as f32 - o[a]) / d[a];
                    (t0[a], t1[a], tm[a]) = (at(near[a]), at(near[a] + sg[a] * size), at(near[a] + sg[a] * half));
                }
            }
            (t0, t1, tm)
        };
        // Whether the cells the ray steps through meet a node with these distances: the events
        // (a distance and an axis, ordered by the distance, the lower axis first on a tie, as
        // the steps cross them) of its last entry on an axis come before those of its first
        // exit, the exit not before the ray began, the entry within `[t_in, t_out]`.
        let meets = |t0: [f32; 3], t1: [f32; 3]| {
            let (enter, leave) = (t0.into_iter().fold(f32::NEG_INFINITY, f32::max), t1.into_iter().fold(f32::INFINITY, f32::min));
            let (by, out) = ([2, 1, 0].into_iter().find(|&a| t0[a] >= enter), (0..3).find(|&a| t1[a] <= leave));
            (enter < leave || (enter == leave && by < out)) && leave >= t_in && enter <= t_out
        };
        // Whether a box of cells is not behind the cell the ray begins in (the cells it steps
        // through never go back on an axis, nor leave the ray's cell on an axis it is still on).
        let ahead = |blo: [i32; 3], bhi: [i32; 3]| {
            (0..3).all(|a| match d[a] {
                0.0 => blo[a] <= start[a] && start[a] < bhi[a],
                v if v > 0.0 => bhi[a] > start[a],
                _ => blo[a] <= start[a],
            })
        };
        let mut near = [[0i32; 3]; DEPTH];
        let mut f_t0 = [[0.0f32; 3]; DEPTH];
        let mut f_t1 = [[0.0f32; 3]; DEPTH];
        let mut f_tm = [[0.0f32; 3]; DEPTH];
        let mut next = [8u32; DEPTH];
        near[0] = [0, 1, 2].map(|a| if sg[a] > 0 { lo[a] } else { lo[a] + (1 << root) });
        (f_t0[0], f_t1[0], f_tm[0]) = times(near[0], root);
        next[0] = first_node(f_t0[0], f_tm[0]);
        let mut depth = 0;
        let mut at = Cursor::default();
        // The cell the ray begins in is the first it steps through, where it entered the bounds
        // or began; the descent skips it.
        let material = if cursor { self.0.material_at(start, &mut at) } else { self.0.material(start) };
        if material != 0 {
            return Some(Hit::new(t_in, start, material).orientation(|| {
                let mut n = [0.0; 3];
                if let Some(a) = axis {
                    n[a] = -sg[a] as f32;
                }
                n
            }));
        }
        for _ in 0..MOST {
            let child = next[depth];
            if child == 8 {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                continue;
            }
            let level = root - depth - 1;
            let half = 1i32 << level;
            next[depth] = next_node(child, f_tm[depth], f_t1[depth]);
            // The child: its corner and its distances, those of the node cut at the middle.
            let (mut corner, mut c0, mut c1) = (near[depth], f_t0[depth], f_t1[depth]);
            for a in 0..3 {
                if child & (4 >> a) != 0 {
                    corner[a] += sg[a] * half;
                    c0[a] = f_tm[depth][a];
                } else {
                    c1[a] = f_tm[depth][a];
                }
            }
            // Its box in cells; skipped outside the bounds, behind the ray's cell, or (unless it
            // holds that cell, the first the ray steps through) not met by the steps.
            let blo = [0, 1, 2].map(|a| if sg[a] > 0 { corner[a] } else { corner[a] - half });
            let bhi = blo.map(|v| v + half);
            let holds = (0..3).all(|a| blo[a] <= start[a] && start[a] < bhi[a]);
            if (0..3).any(|a| bhi[a] <= lo[a] || blo[a] >= hi[a]) || !ahead(blo, bhi) || !(holds || meets(c0, c1)) {
                continue;
            }
            if level == 0 {
                let material = if blo == start { 0 } else if cursor { self.0.material_at(blo, &mut at) } else { self.0.material(blo) };
                if material == 0 {
                    continue;
                }
                // Entered at the greatest distance of its three axes (the highest on a tie).
                let latest = c0.into_iter().fold(f32::NEG_INFINITY, f32::max);
                let across = [2, 1, 0].into_iter().find(|&a| c0[a] >= latest);
                return Some(Hit::new(latest, blo, material).orientation(|| {
                    let mut n = [0.0; 3];
                    if let Some(a) = across {
                        n[a] = -sg[a] as f32;
                    }
                    n
                }));
            }
            if skip {
                let (clo, chi) = ([0, 1, 2].map(|a| blo[a].max(lo[a])), [0, 1, 2].map(|a| bhi[a].min(hi[a])));
                if is_empty(&self.0, cursor, clo, chi, &mut at) {
                    continue;
                }
            }
            depth += 1;
            near[depth] = corner;
            (f_t0[depth], f_t1[depth], f_tm[depth]) = times(corner, level);
            next[depth] = first_node(f_t0[depth], f_tm[depth]);
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = "
fn $self.t_near(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>) -> vec3<f32> {
    return select(vec3<f32>(-3.0e38), (vec3<f32>(corner) - o) / d, d != vec3<f32>(0.0));
}
fn $self.t_far(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>, sg: vec3<i32>, size: i32) -> vec3<f32> {
    return select(vec3<f32>(3.0e38), (vec3<f32>(corner + sg * size) - o) / d, d != vec3<f32>(0.0));
}
fn $self.t_mid(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>, sg: vec3<i32>, hs: i32) -> vec3<f32> {
    let behind = select(vec3<f32>(-3.0e38), vec3<f32>(3.0e38), o < vec3<f32>(corner + vec3<i32>(hs)));
    return select(behind, (vec3<f32>(corner + sg * hs) - o) / d, d != vec3<f32>(0.0));
}
fn $self.meets(t0: vec3<f32>, t1: vec3<f32>, tin: f32, tout: f32) -> bool {
    let enter = max(t0.x, max(t0.y, t0.z));
    let leave = min(t1.x, min(t1.y, t1.z));
    var by = 0;
    if (t0.y >= enter) { by = 1; }
    if (t0.z >= enter) { by = 2; }
    var out = 2;
    if (t1.y <= leave) { out = 1; }
    if (t1.x <= leave) { out = 0; }
    return (enter < leave || (enter == leave && by < out)) && leave >= tin && enter <= tout;
}
fn $self.first_node(t0: vec3<f32>, tm: vec3<f32>) -> u32 {
    var child = 0u;
    if (t0.x > t0.y && t0.x > t0.z) {
        child = select(0u, 2u, tm.y < t0.x) | select(0u, 1u, tm.z < t0.x);
    } else if (t0.y > t0.z) {
        child = select(0u, 4u, tm.x < t0.y) | select(0u, 1u, tm.z < t0.y);
    } else {
        child = select(0u, 4u, tm.x < t0.z) | select(0u, 2u, tm.y < t0.z);
    }
    return child;
}
fn $self.next_node(child: u32, tm: vec3<f32>, t1: vec3<f32>) -> u32 {
    let bits = vec3<u32>(4u, 2u, 1u);
    let far = select(tm, t1, (vec3<u32>(child) & bits) != vec3<u32>(0u));
    var best = 0;
    if (far.y < far[best]) { best = 1; }
    if (far.z < far[best]) { best = 2; }
    if ((child & bits[best]) == 0u) { return child | bits[best]; }
    return 8u;
}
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
    let sg = select(vec3<i32>(1), vec3<i32>(-1), d < vec3<f32>(0.0));
    let extent = max(hi.x - lo.x, max(hi.y - lo.y, hi.z - lo.z));
    var root = 1u;
    for (; root < 30u && (1 << root) < extent; root++) {}
    var f_near: array<vec3<i32>, 32>;
    var f_t0: array<vec3<f32>, 32>;
    var f_t1: array<vec3<f32>, 32>;
    var f_tm: array<vec3<f32>, 32>;
    var f_next: array<u32, 32>;
    let size0 = 1 << root;
    f_near[0] = select(lo + vec3<i32>(size0), lo, sg > vec3<i32>(0));
    f_t0[0] = $self.t_near(o, d, f_near[0]);
    f_t1[0] = $self.t_far(o, d, f_near[0], sg, size0);
    f_tm[0] = $self.t_mid(o, d, f_near[0], sg, size0 >> 1u);
    f_next[0] = $self.first_node(f_t0[0], f_tm[0]);
    var depth = 0;
$if volume.cursor
    var at: $volume.cursor;
$end
$if volume.cursor
    let first_mat = $volume.material_at(cell, &at);
$else
    let first_mat = $volume.material(cell);
$end
    if (first_mat != 0u) {
        var h: $type.query;
        h.t = t0; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = first_mat;
$holds query.orientation
        var n = vec3<f32>(0.0);
        if (axis >= 0) { n[axis] = f32(-sg[axis]); }
        h.nx = n.x; h.ny = n.y; h.nz = n.z;
$end
        return h;
    }
    for (var i = 0; i < 1048576; i++) {
        let child = f_next[depth];
        if (child == 8u) {
            if (depth == 0) { return miss; }
            depth--;
            continue;
        }
        let level = root - u32(depth) - 1u;
        let hs = 1 << level;
        f_next[depth] = $self.next_node(child, f_tm[depth], f_t1[depth]);
        var corner = f_near[depth];
        var c0 = f_t0[depth];
        var c1 = f_t1[depth];
        let tmv = f_tm[depth];
        for (var a = 0; a < 3; a++) {
            if ((child & (4u >> u32(a))) != 0u) {
                corner[a] += sg[a] * hs;
                c0[a] = tmv[a];
            } else {
                c1[a] = tmv[a];
            }
        }
        let m_enter = max(c0.x, max(c0.y, c0.z));
        let blo = select(corner - vec3<i32>(hs), corner, sg > vec3<i32>(0));
        let bhi = blo + vec3<i32>(hs);
        if (any(bhi <= lo) || any(blo >= hi)) { continue; }
        let holds = all(blo <= cell) && all(cell < bhi);
        if (!(holds || $self.meets(c0, c1, t0, t1))) { continue; }
        var behind = false;
        for (var a = 0; a < 3; a++) {
            if (d[a] == 0.0) {
                behind = behind || blo[a] > cell[a] || cell[a] >= bhi[a];
            } else if (d[a] > 0.0) {
                behind = behind || bhi[a] <= cell[a];
            } else {
                behind = behind || blo[a] > cell[a];
            }
        }
        if (behind) { continue; }
        if (level == 0u) {
$if volume.cursor
            let mat = $volume.material_at(blo, &at);
$else
            let mat = $volume.material(blo);
$end
            if (mat == 0u || all(blo == cell)) { continue; }
            var th = m_enter;
            var across = 0;
            if (c0.y >= m_enter) { across = 1; }
            if (c0.z >= m_enter) { across = 2; }
            var h: $type.query;
            h.t = th; h.cx = blo.x; h.cy = blo.y; h.cz = blo.z; h.material = mat;
$holds query.orientation
            var n = vec3<f32>(0.0);
            if (across >= 0) { n[across] = f32(-sg[across]); }
            h.nx = n.x; h.ny = n.y; h.nz = n.z;
$end
            return h;
        }
$if volume.empty
        var is_empty = false;
$if volume.cursor
        is_empty = $volume.empty_at(max(blo, lo), min(bhi, hi), &at);
$else
        is_empty = $volume.empty(max(blo, lo), min(bhi, hi));
$end
        if (is_empty) { continue; }
$end
        depth++;
        f_near[depth] = corner;
        f_t0[depth] = $self.t_near(o, d, corner);
        f_t1[depth] = $self.t_far(o, d, corner, sg, hs);
        f_tm[depth] = $self.t_mid(o, d, corner, sg, hs >> 1u);
        f_next[depth] = $self.first_node(f_t0[depth], f_tm[depth]);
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
            "Traverses an implicit octree over the volume's bounds by the parametric method of Revelles et al. to the first non-empty cell, skipping the nodes the volume's empty-cube function reports empty.",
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
