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
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// How it steps.
#[derive(Clone, Copy)]
pub struct Steps;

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

impl Stepping for Steps {
    const CHOOSES: &'static [&'static str] = &["empty", "cursor"];
    type Shape = Off<Off<No>>;
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>> {
        let (lo, hi) = walk.bounds;
        let w = Dda::enter(ray, lo, hi, tmax)?;
        let (t_in, t_out, start) = (w.t, w.t_out, w.cell);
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
        let material = walk.material(start, &mut at);
        if material != 0 {
            return Some(Hit::of(none, t_in, start, material).orientation(|| w.normal().map(f32::from)));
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
                let material = if blo == start { 0 } else { walk.material(blo, &mut at) };
                if material == 0 {
                    continue;
                }
                // Entered at the greatest distance of its three axes (the highest on a tie), of
                // those crossed: the ray begins inside an axis it goes up from its lower face.
                let latest = c0.into_iter().fold(f32::NEG_INFINITY, f32::max);
                let across = [2, 1, 0].into_iter().find(|&a| c0[a] >= latest && !(d[a] > 0.0 && o[a] == blo[a] as f32));
                return Some(Hit::of(none, latest, blo, material).orientation(|| {
                    let mut n = [0.0; 3];
                    if let Some(a) = across {
                        n[a] = -sg[a] as f32;
                    }
                    n
                }));
            }
            if walk.skips() {
                let (clo, chi) = ([0, 1, 2].map(|a| blo[a].max(lo[a])), [0, 1, 2].map(|a| bhi[a].min(hi[a])));
                if walk.empty(clo, chi, &mut at) {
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
const WGSL: &str = concat!(
    crate::edges::voxel_volume::stepping::hit_wgsl!(),
    "
fn $self.t_near(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>) -> vec3<f32> {
    return select(vec3<f32>(-FAR), (vec3<f32>(corner) - o) / d, d != vec3<f32>(0.0));
}
fn $self.t_far(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>, sg: vec3<i32>, size: i32) -> vec3<f32> {
    return select(vec3<f32>(FAR), (vec3<f32>(corner + sg * size) - o) / d, d != vec3<f32>(0.0));
}
fn $self.t_mid(o: vec3<f32>, d: vec3<f32>, corner: vec3<i32>, sg: vec3<i32>, hs: i32) -> vec3<f32> {
    let behind = select(vec3<f32>(-FAR), vec3<f32>(FAR), o < vec3<f32>(corner + vec3<i32>(hs)));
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
    let w = volume_dda_enter(ray, lo, hi, tmax);
    if (!w.inside) { return miss; }
    let o = ray.origin;
    let d = ray.dir;
    let t0 = w.t;
    let t1 = w.t_out;
    let cell = w.cell;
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
        return $self.hit(w, first_mat);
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
            var across = -1;
            for (var a = 0; a < 3; a++) {
                if (c0[a] >= m_enter && !(d[a] > 0.0 && o[a] == f32(blo[a]))) { across = a; }
            }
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
"
);

/// Its node, of the choices `C`.
pub type Node<C> = walks::Node<Steps, C>;

pub type Is<'s> = crate::nodes::volume_query::VolumeQuery<'s>;

pub fn component() -> Component {
    walks::component(
        "Traverses an implicit octree over the volume's bounds by the parametric method of Revelles et al. to the first non-empty cell, skipping the nodes the volume's empty-cube function reports empty.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}

#[cfg(test)]
mod tests {
    use crate::edges::{ray_query::{self, RayQuery}, voxel_volume};
    use super::*;
    use std::sync::Arc;

    /// Its hits, with and without the volume's empty-cube function, are the reference's.
    #[test]
    fn it_hits_what_the_references_stepping_hits() {
        let of = |cells: &[([i32; 3], u16)]| -> voxel_volume::Value {
            Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells: cells.to_vec() })
        };
        ray_query::hits_what_the_references_stepping_hits([
            &|cells, ray| Walk::<_, _, Off<Off<No>>>::over(of(cells), Steps).cast(ray, 1000.0),
            &|cells, ray| Walk::<_, _, mr_core::On<Off<No>>>::over(of(cells), Steps).cast(ray, 1000.0),
        ]);
    }
}
