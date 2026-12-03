//! A walk: samples the ray at a fixed step (the knob `step`, in units of the ray's direction,
//! from where it enters the volume's bounds) and reports the first sample in a non-empty cell.
//! Lossy by design: a cell the ray crosses between two samples is missed, the distance of a hit
//! is the sample's (up to a step past the face), and the face (the hit's orientation) is
//! guessed from the last step, the one of the axes whose cell index changed that was crossed
//! last (from the point of entry for a first sample). It scores below 100 % against the
//! references, by the cells it misses; a step far below the cells' size scores nearer to it.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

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


/// The step between samples, in units of the ray's direction; a step below [`LEAST`] is [`LEAST`].
const STEP: f64 = 0.5;
const LEAST: f32 = 1.0 / 64.0;
/// At most this many samples of a ray.
const MOST: u32 = 1 << 14;

/// The march over volume `V`, its step, with the volume's bounds asked once when it is made.
pub struct March<V>(V, ([i32; 3], [i32; 3]), f32);

impl<V: VoxelVolume, O: Set> RayQuery<O> for March<V> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (lo, hi) = self.1;
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (t_in, t_out, axis) = enter(ray, lo.map(|v| v as f32), hi.map(|v| v as f32), tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = self.2.max(LEAST);
        let samples = (((t_out - t_in) / step) as u32).min(MOST);
        let mut before: Option<[i32; 3]> = None;
        for k in 0..=samples {
            let t = t_in + k as f32 * step;
            let cell = [0, 1, 2].map(|a| (o[a] + d[a] * t).floor() as i32);
            if (0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]) {
                let material = self.0.material(cell);
                if material != 0 {
                    // The axis crossed last of those whose cell changed since the last sample.
                    let last = |a: usize| (cell[a] + (d[a] < 0.0) as i32) as f32 - o[a];
                    let crossed = before.map_or(axis, |b| {
                        (0..3).filter(|&a| cell[a] != b[a] && d[a] != 0.0).max_by(|&x, &y| (last(x) / d[x]).total_cmp(&(last(y) / d[y])))
                    });
                    return Some(Hit::new(t, cell, material).orientation(|| {
                        let mut n = [0.0; 3];
                        if let Some(a) = crossed {
                            n[a] = if d[a] > 0.0 { -1.0 } else { 1.0 };
                        }
                        n
                    }));
                }
            }
            before = Some(cell);
        }
        None
    }
}

/// The same march in WGSL.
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
    let step = max(f32($knob.step), 0.015625);
    let samples = min(u32((t1 - t0) / step), 16384u);
    var before = vec3<i32>(0);
    var seen = false;
    for (var k = 0u; k <= samples; k++) {
        let t = t0 + f32(k) * step;
        let cell = vec3<i32>(floor(o + d * t));
        if (all(cell >= lo) && all(cell < hi)) {
            let m = $volume.material(cell);
            if (m != 0u) {
                var h: $type.query;
                h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = m;
$holds query.orientation
                var crossed = axis;
                var latest = 0.0;
                if (seen) {
                    crossed = -1;
                    for (var a = 0; a < 3; a++) {
                        if (cell[a] != before[a] && d[a] != 0.0) {
                            let n = (f32(cell[a] + select(0, 1, d[a] < 0.0)) - o[a]) / d[a];
                            if (crossed < 0 || n >= latest) { crossed = a; latest = n; }
                        }
                    }
                }
                var normal = vec3<f32>(0.0);
                if (crossed >= 0) { normal[crossed] = select(1.0, -1.0, d[crossed] > 0.0); }
                h.nx = normal.x; h.ny = normal.y; h.nz = normal.z;
$end
                return h;
            }
        }
        before = cell;
        seen = true;
    }
    return miss;
}
";

/// The node; its fields: the parts its query's hits hold ([`ray_query::held_out`]), the step.
pub struct Node(u32, f32);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike: the march over the volume.
#[inline]
pub fn cast<V: VoxelVolume>(node: &Node, volume: V) -> March<V> {
    let bounds = volume.bounds();
    March(volume, bounds, node.1)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(self, volume.clone()));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![voxel_volume::port("volume")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "step",
            default: STEP,
            doc: "the distance between samples along the ray, in units of the ray's direction (at least 1/64)",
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
        ..Component::new(
            "Samples the ray at a fixed step and reports the first non-empty cell: lossy, thin cells missed.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0), k.get("step") as f32))),
        )
    }
}
