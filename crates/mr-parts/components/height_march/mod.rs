//! A heightfield march: steps a ray column by column through a heightfield's (x, z) bounds
//! (Amanatides and Woo in the plane) and stops at the first column whose solid span the ray
//! meets while over it. One ray per call, any camera.
use crate::edges::{
    heightfield,
    ray_query::{self, Hit, Orient, RayQuery},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The plane's axes in a ray's coordinates.
const AXES: [usize; 2] = [0, 2];

struct March(heightfield::Value);

impl<O: Orient> RayQuery<O> for March {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (lo, hi) = self.0.bounds();
        if (0..2).any(|i| hi[i] <= lo[i]) {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        // Where the ray enters the plane's box within [0, tmax], and the axis entered.
        let (mut t, mut t_out, mut axis) = (0.0f32, tmax, None);
        for (i, a) in AXES.into_iter().enumerate() {
            let (l, h) = (lo[i] as f32, hi[i] as f32);
            if d[a] == 0.0 {
                if o[a] < l || o[a] >= h {
                    return None;
                }
                continue;
            }
            let (ta, tb) = ((l - o[a]) / d[a], (h - o[a]) / d[a]);
            let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
            if near > t {
                (t, axis) = (near, Some(i));
            }
            t_out = t_out.min(far);
        }
        if t > t_out {
            return None;
        }
        let step = AXES.map(|a| if d[a] > 0.0 { 1 } else { -1 });
        let mut cell = [0; 2];
        for (i, a) in AXES.into_iter().enumerate() {
            cell[i] = if axis == Some(i) {
                if step[i] > 0 { lo[i] } else { hi[i] - 1 }
            } else {
                ((o[a] + d[a] * t).floor() as i32).clamp(lo[i], hi[i] - 1)
            };
        }
        let mut normal = [0i8; 3];
        if let Some(i) = axis {
            normal[AXES[i]] = -step[i] as i8;
        }
        // The distance to each side this column is left through, computed afresh (no drift).
        let next = |cell: [i32; 2], i: usize| {
            let a = AXES[i];
            if d[a] == 0.0 { f32::INFINITY } else { ((cell[i] + (step[i] > 0) as i32) as f32 - o[a]) / d[a] }
        };
        let limit = (0..2).map(|i| (hi[i] - lo[i]) as usize).sum::<usize>() + 1;
        for _ in 0..limit {
            let i = if next(cell, 0) <= next(cell, 1) { 0 } else { 1 };
            let leave = next(cell, i).min(t_out);
            if let Some(c) = self.0.column(cell[0], cell[1]) {
                // The span of t over which the ray is within the column's heights.
                let (b, top) = (c.bottom as f32, c.top as f32 + 1.0);
                let (y0, y1) = if d[1] == 0.0 {
                    if o[1] < b || o[1] >= top {
                        (f32::INFINITY, f32::NEG_INFINITY)
                    } else {
                        (f32::NEG_INFINITY, f32::INFINITY)
                    }
                } else {
                    let (ta, tb) = ((b - o[1]) / d[1], (top - o[1]) / d[1]);
                    if ta < tb { (ta, tb) } else { (tb, ta) }
                };
                if t.max(y0) <= leave.min(y1) {
                    let y = if y0 > t {
                        normal = [0, if d[1] > 0.0 { -1 } else { 1 }, 0];
                        if d[1] > 0.0 { c.bottom } else { c.top }
                    } else {
                        ((o[1] + d[1] * t).floor() as i32).clamp(c.bottom, c.top)
                    };
                    return Some(Hit::new(t.max(y0), [cell[0], y, cell[1]], c.material, || normal.map(f32::from)));
                }
            }
            t = next(cell, i);
            cell[i] += step[i];
            if t > t_out || cell[i] < lo[i] || cell[i] >= hi[i] {
                return None;
            }
            normal = [0; 3];
            normal[AXES[i]] = -step[i] as i8;
        }
        None
    }
}

/// The same march in WGSL.
const WGSL: &str = "
$holds query.orientation
alias $self.Hit = HitN;
$else
alias $self.Hit = Hit;
$end
fn $self.query.cast(ray: Ray, tmax: f32) -> $self.Hit {
    var miss: $self.Hit;
    let lo = $heightfield.bounds_min();
    let hi = $heightfield.bounds_max();
    if (any(hi <= lo)) { return miss; }
    let o = vec2<f32>(ray.origin.x, ray.origin.z);
    let d = vec2<f32>(ray.dir.x, ray.dir.z);
    let lof = vec2<f32>(lo);
    let hif = vec2<f32>(hi);
    var t = 0.0;
    var t_out = tmax;
    var axis = -1;
    for (var a = 0; a < 2; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lof[a] || o[a] >= hif[a]) { return miss; }
            continue;
        }
        let ta = (lof[a] - o[a]) / d[a];
        let tb = (hif[a] - o[a]) / d[a];
        let near = select(tb, ta, ta < tb);
        let far = select(ta, tb, ta < tb);
        if (near > t) { t = near; axis = a; }
        t_out = min(t_out, far);
    }
    if (t > t_out) { return miss; }
    let step = select(vec2<i32>(-1), vec2<i32>(1), d > vec2<f32>(0.0));
    var cell: vec2<i32>;
$holds query.orientation
    var normal = vec3<i32>(0);
$end
    for (var a = 0; a < 2; a++) {
        if (axis == a) {
            cell[a] = select(hi[a] - 1, lo[a], step[a] > 0);
        } else {
            cell[a] = clamp(i32(floor(o[a] + d[a] * t)), lo[a], hi[a] - 1);
        }
    }
$holds query.orientation
    if (axis == 0) { normal.x = -step.x; }
$end
$holds query.orientation
    if (axis == 1) { normal.z = -step.y; }
$end
    let oy = ray.origin.y;
    let dy = ray.dir.y;
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + 1;
    for (var n = 0; n < limit; n++) {
        var nx = 1e30;
        var nz = 1e30;
        if (d.x != 0.0) { nx = (f32(cell.x + select(0, 1, step.x > 0)) - o.x) / d.x; }
        if (d.y != 0.0) { nz = (f32(cell.y + select(0, 1, step.y > 0)) - o.y) / d.y; }
        let i = select(1, 0, nx <= nz);
        let leave = min(select(nz, nx, i == 0), t_out);
        let c = $heightfield.column(cell.x, cell.y);
        if (c.material != 0u) {
            let b = f32(c.bottom);
            let top = f32(c.top) + 1.0;
            var y0 = 1e30;
            var y1 = -1e30;
            if (dy == 0.0) {
                if (oy >= b && oy < top) { y0 = -1e30; y1 = 1e30; }
            } else {
                let ta = (b - oy) / dy;
                let tb = (top - oy) / dy;
                y0 = min(ta, tb);
                y1 = max(ta, tb);
            }
            if (max(t, y0) <= min(leave, y1)) {
                var y: i32;
                if (y0 > t) {
$holds query.orientation
                    normal = vec3<i32>(0, select(1, -1, dy > 0.0), 0);
$end
                    y = select(c.top, c.bottom, dy > 0.0);
                } else {
                    y = clamp(i32(floor(oy + dy * t)), c.bottom, c.top);
                }
$holds query.orientation
                return HitN(max(t, y0), cell.x, y, cell.y, f32(normal.x), f32(normal.y), f32(normal.z), c.material);
$else
                return Hit(max(t, y0), cell.x, y, cell.y, c.material);
$end
            }
        }
        t = select(nz, nx, i == 0);
        cell[i] += step[i];
        if (t > t_out || cell[i] < lo[i] || cell[i] >= hi[i]) { return miss; }
$holds query.orientation
        normal = vec3<i32>(0);
$end
$holds query.orientation
        if (i == 0) { normal.x = -step.x; } else { normal.z = -step.y; }
$end
    }
    return miss;
}
";

/// Whether its query's hits hold the orientation.
struct Node(bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let field: &heightfield::Value = io.input(0);
        ray_query::put(io, 0, self.0, March(field.clone()));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Steps column by column through the heightfield to the first solid span the ray meets.",
        inputs: vec![heightfield::port("heightfield")],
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
        new: |k| Box::new(Node(k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
