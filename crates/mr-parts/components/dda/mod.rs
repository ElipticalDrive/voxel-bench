//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it of each aligned cube of [`CUBE`] cells a side the walk enters and
//! jumps over an empty one to where the stepping would leave it, crossing the same faces at the
//! same distances (so it hits exactly what the plain walk hits); else its plain code is built.
//! Where its volume offers a cursor, the walk keeps it from one lookup to the next along the
//! ray (each lookup resuming where the last left off); else its code holds none.
use crate::edges::{
    ray_query::{self, Hit, Orient, RayQuery},
    voxel_volume,
};
use mr_core::{Access, Component, Cursor, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// Where a ray enters the box `[lo, hi)` within `[0, tmax]`: `(t_in, t_out, axis entered)`,
/// the axis `None` when it starts inside.
fn enter(ray: &Ray, lo: [f32; 3], hi: [f32; 3], tmax: f32) -> Option<(f32, f32, Option<usize>)> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        let (o, d) = (ray.origin[a], ray.dir[a]);
        if d == 0.0 {
            if o < lo[a] || o >= hi[a] {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((lo[a] - o) / d, (hi[a] - o) / d);
        let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
        if near > t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    (t0 <= t1).then_some((t0, t1, axis))
}

/// The side of the cubes asked `empty`, in cells (`1 << SHIFT`); cubes are aligned to it.
const SHIFT: u32 = 2;
const CUBE: i32 = 1 << SHIFT;

/// The walk; `SKIP`: the code asking `empty`, `CURSOR`: the code keeping a cursor (each
/// chosen when its node is made).
struct Walk<const SKIP: bool, const CURSOR: bool>(voxel_volume::Value);

impl<const SKIP: bool, const CURSOR: bool, O: Orient> RayQuery<O> for Walk<SKIP, CURSOR> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (lo, hi) = self.0.bounds();
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (lof, hif) = (lo.map(|v| v as f32), hi.map(|v| v as f32));
        let (mut t, t_out, axis) = enter(ray, lof, hif, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let mut cell = [0; 3];
        for a in 0..3 {
            cell[a] = if axis == Some(a) {
                if step[a] > 0 { lo[a] } else { hi[a] - 1 }
            } else {
                ((o[a] + d[a] * t).floor() as i32).clamp(lo[a], hi[a] - 1)
            };
        }
        let mut normal = [0i8; 3];
        if let Some(a) = axis {
            normal[a] = -step[a] as i8;
        }
        // Each step leaves the box through one face; at most the sum of its sides.
        let limit = (0..3).map(|a| (hi[a] - lo[a]) as usize).sum::<usize>() + 1;
        // The distance to face `f` of axis `a` (where a cell index changes), as each step
        // computes it.
        let face = |a: usize, f: i32| if d[a] == 0.0 { f32::INFINITY } else { (f as f32 - o[a]) / d[a] };
        // The cube last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..limit {
            if SKIP && cell.map(|v| v >> SHIFT) != asked {
                asked = cell.map(|v| v >> SHIFT);
                let clo = asked.map(|v| v << SHIFT);
                let chi = clo.map(|v| v + CUBE);
                if if CURSOR { self.0.empty_at(clo, chi, &mut at) } else { self.0.empty(clo, chi) } {
                    // Per axis the face crossed on leaving the cube or the bounds; the first
                    // crossed (the lowest axis on a tie, as each step chooses) ends the jump.
                    let stop = [0, 1, 2].map(|a| if step[a] > 0 { (clo[a] + CUBE).min(hi[a]) } else { clo[a].max(lo[a]) });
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
            let material = if CURSOR { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(t, cell, material, || normal.map(f32::from)));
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
$holds query.orientation
alias $self.Hit = HitN;
$else
alias $self.Hit = Hit;
$end
fn $self.query.cast(ray: Ray, tmax: f32) -> $self.Hit {
    var miss: $self.Hit;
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
        if (d[a] == 0.0) {
            if (o[a] < lof[a] || o[a] >= hif[a]) { return miss; }
            continue;
        }
        let ta = (lof[a] - o[a]) / d[a];
        let tb = (hif[a] - o[a]) / d[a];
        let near = select(tb, ta, ta < tb);
        let far = select(ta, tb, ta < tb);
        if (near > t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return miss; }
    var t = t0;
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    var cell: vec3<i32>;
$holds query.orientation
    var normal = vec3<i32>(0);
$end
    for (var a = 0; a < 3; a++) {
        if (axis == a) {
            cell[a] = select(hi[a] - 1, lo[a], step[a] > 0);
$holds query.orientation
            normal[a] = -step[a];
$end
        } else {
            cell[a] = clamp(i32(floor(o[a] + d[a] * t)), lo[a], hi[a] - 1);
        }
    }
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.empty
    var asked = vec3<i32>(-2147483647 - 1);
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        if (any((cell >> vec3<u32>(2u)) != asked)) {
            asked = cell >> vec3<u32>(2u);
            let clo = asked << vec3<u32>(2u);
$if volume.cursor
            if ($volume.empty_at(clo, clo + vec3<i32>(4), &at)) {
$else
            if ($volume.empty(clo, clo + vec3<i32>(4))) {
$end
                var stop: vec3<i32>;
                var a = -1;
                var ta = 0.0;
                for (var x = 0; x < 3; x++) {
                    stop[x] = select(max(clo[x], lo[x]), min(clo[x] + 4, hi[x]), step[x] > 0);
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
$end
$holds query.orientation
                normal[a] = -step[a];
$end
                continue;
            }
        }
$end
$if volume.cursor
        let m = $volume.material_at(cell, &at);
$else
        let m = $volume.material(cell);
$end
        if (m != 0u) {
$holds query.orientation
            return HitN(t, cell.x, cell.y, cell.z, f32(normal.x), f32(normal.y), f32(normal.z), m);
$else
            return Hit(t, cell.x, cell.y, cell.z, m);
$end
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
$end
$holds query.orientation
        normal[best] = -step[best];
$end
    }
    return miss;
}
";

/// The node; its field: whether its query's hits hold the orientation.
struct Node<const SKIP: bool, const CURSOR: bool>(bool);

impl<const SKIP: bool, const CURSOR: bool> DynNode for Node<SKIP, CURSOR> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, Walk::<SKIP, CURSOR>(volume.clone()));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Steps cell by cell through the volume's bounds to the first non-empty cell.",
        inputs: vec![voxel_volume::port("volume").chooses("empty").chooses("cursor")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k| {
            let o = k.output_holds(0, ray_query::ORIENTATION);
            match (k.offered(0, "empty"), k.offered(0, "cursor")) {
                (false, false) => Box::new(Node::<false, false>(o)),
                (false, true) => Box::new(Node::<false, true>(o)),
                (true, false) => Box::new(Node::<true, false>(o)),
                (true, true) => Box::new(Node::<true, true>(o)),
            }
        },
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        known: mr_core::known::none,
        // Measured: for rays inside the volume's bounds it visits exactly the cells of a walk
        // stepping face by face, scalar and wgsl alike.
        cases: mr_core::Cases { decides: vec![], keeps: vec![mr_core::Keeps { case: "contact", mode: "step", apis: &[] }] },
    }
}

