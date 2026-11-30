//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell.
use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Hit, RayQuery},
    voxel_volume,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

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

struct Walk(voxel_volume::Value);

impl RayQuery for Walk {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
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
        for _ in 0..limit {
            let material = self.0.material(cell);
            if material != 0 {
                return Some(Hit { t, cell, normal, material });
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
fn $self.query.cast(ray: Ray, tmax: f32) -> Hit {
    var miss: Hit;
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
    var normal = vec3<i32>(0);
    for (var a = 0; a < 3; a++) {
        if (axis == a) {
            cell[a] = select(hi[a] - 1, lo[a], step[a] > 0);
            normal[a] = -step[a];
        } else {
            cell[a] = clamp(i32(floor(o[a] + d[a] * t)), lo[a], hi[a] - 1);
        }
    }
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
    for (var i = 0; i < limit; i++) {
        let m = $volume.material(cell);
        if (m != 0u) {
            return Hit(t, cell.x, cell.y, cell.z, normal.x, normal.y, normal.z, m);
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
        normal = vec3<i32>(0);
        normal[best] = -step[best];
    }
    return miss;
}
";

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        io.put::<ray_query::Value>(0, Arc::new(Walk(volume.clone())));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Steps cell by cell through the volume's bounds to the first non-empty cell.",
        inputs: vec![voxel_volume::port("volume")],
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
        new: |_| Box::new(Node),
        code: vec![("wgsl", WGSL)],
        role: mr_core::Role::Technique,
        known: mr_core::known::none,
    }
}
