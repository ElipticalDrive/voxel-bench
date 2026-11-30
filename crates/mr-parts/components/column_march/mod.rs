//! A column march over a heightfield: one call per column of the screen. The column's rays are
//! taken as lying in one vertical plane; the call walks the heightfield's cells along that
//! plane's ground line front to back, meets each still uncovered pixel's ray with the columns
//! it passes, and stops a pixel at its nearest hit (the y-buffer: covered pixels drop out).
//! Each pixel is written once (a scatter, unique); nothing hit: `Hit::MISS`.
//!
//! Only a camera whose screen columns are vertical planes (eye level, looking up or down by lens
//! shift) gives exact images. The knob `tilt` says what to do with other cameras: `0` (exact)
//! refuses them; `1` (project) moves every ray of a column into the vertical plane of its
//! column, keeping its slope, as classic voxel-space renderers do.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    field::{self, Field},
    heightfield::{self, Column, Heightfield},
    ray_query::Hit,
};
use mr_core::{Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Screen, Write};

/// How far a ray of a column may stray from the column's vertical plane and still count as
/// in it (exact mode), in units of its direction and of the world.
const IN_PLANE: f32 = 1e-4;

struct Node {
    tmax: f32,
    project: bool,
}

/// Where `ray` first meets the solid box of the column at `(x, z)`, within `0..=tmax`: the same
/// slab test as the reference walk's, over the whole column.
#[inline]
fn meet(ray: &Ray, x: i32, z: i32, col: Column, tmax: f32) -> Option<Hit> {
    let lo = [x as f32, col.bottom as f32, z as f32];
    let hi = [x as f32 + 1.0, col.top as f32 + 1.0, z as f32 + 1.0];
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
    if t0 > t1 {
        return None;
    }
    let mut normal = [0i8; 3];
    let y = match axis {
        Some(a) => {
            normal[a] = if ray.dir[a] > 0.0 { -1 } else { 1 };
            match a {
                1 if ray.dir[1] < 0.0 => col.top,
                1 => col.bottom,
                _ => ((ray.origin[1] + t0 * ray.dir[1]).floor() as i32).clamp(col.bottom, col.top),
            }
        }
        None => (ray.origin[1].floor() as i32).clamp(col.bottom, col.top),
    };
    Some(Hit { t: t0, cell: [x, y, z], normal, material: col.material })
}

/// The 2D cells a line from `p` along unit `g` crosses, in order, with the distance along the
/// line at which it enters each, until `end`.
fn cells_along(p: [f64; 2], g: [f64; 2], start: f64, end: f64, mut visit: impl FnMut([i32; 2], f64) -> bool) {
    let at = |s: f64| [p[0] + g[0] * s, p[1] + g[1] * s];
    let q = at(start);
    let mut cell = [q[0].floor() as i32, q[1].floor() as i32];
    let step = g.map(|v| if v > 0.0 { 1 } else { -1 });
    // Distance along the line to the next boundary per axis, and between boundaries.
    let mut next = [0, 1].map(|a| {
        if g[a] == 0.0 {
            f64::INFINITY
        } else {
            let edge = cell[a] as f64 + (g[a] > 0.0) as i32 as f64;
            start + (edge - q[a]) / g[a]
        }
    });
    let delta = g.map(|v| if v == 0.0 { f64::INFINITY } else { 1.0 / v.abs() });
    let mut s = start;
    while s <= end {
        if !visit(cell, s) {
            return;
        }
        let a = if next[0] < next[1] { 0 } else { 1 };
        s = next[a];
        cell[a] += step[a];
        next[a] += delta[a];
    }
}

impl Node {
    /// One screen column: its pixels' hits, top to bottom.
    fn column(&self, cam: &dyn Camera, field: &dyn Heightfield, c: u32, screen: Screen, out: &mut [Hit]) {
        let mut rays: Vec<Ray> = (0..screen.h).map(|y| cam.ray([c, y], screen)).collect();
        let flat = |r: &Ray| (r.dir[0] as f64).hypot(r.dir[2] as f64);
        // The ground direction of the column's plane: that of its most horizontal ray.
        let widest = rays.iter().max_by(|a, b| flat(a).total_cmp(&flat(b))).unwrap();
        let len = flat(widest);
        let g = if len > 0.0 { [widest.dir[0] as f64 / len, widest.dir[2] as f64 / len] } else { [1.0, 0.0] };
        let n = [-g[1], g[0]];
        let o0 = rays[0].origin;
        let off = |r: &Ray| (r.origin[0] - o0[0]) as f64 * n[0] + (r.origin[2] - o0[2]) as f64 * n[1];
        let side = |r: &Ray| r.dir[0] as f64 * n[0] + r.dir[2] as f64 * n[1];
        if self.project {
            for r in &mut rays {
                let (o, along) = (off(r), r.dir[0] as f64 * g[0] + r.dir[2] as f64 * g[1]);
                r.origin[0] -= (o * n[0]) as f32;
                r.origin[2] -= (o * n[1]) as f32;
                let d = [g[0] * along, r.dir[1] as f64, g[1] * along];
                let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                r.dir = d.map(|v| (v / l) as f32);
            }
        } else if let Some(y) = rays.iter().position(|r| side(r).abs() > IN_PLANE as f64 || off(r).abs() > (IN_PLANE * (1.0 + o0.iter().map(|v| v.abs()).sum::<f32>())) as f64) {
            panic!(
                "column_march: the ray through pixel ({c}, {y}) is not in the vertical plane of its screen column \
                 (the camera looks up or down); use a level camera with lens shift, or tilt=1 (project)"
            );
        }
        // Rays going forward along the ground line, and those going back (and straight up or
        // down: either), each walked their own way.
        let (forward, back): (Vec<usize>, Vec<usize>) = (0..rays.len()).partition(|&i| {
            rays[i].dir[0] as f64 * g[0] + rays[i].dir[2] as f64 * g[1] >= 0.0
        });
        for (pixels, g) in [(forward, g), (back, [-g[0], -g[1]])] {
            self.walk(&rays, pixels, [o0[0] as f64, o0[2] as f64], g, field, out);
        }
    }

    /// Walks the cells along the line from `p` along `g`, front to back, meeting the rays of
    /// `pixels` (all going that way) with the columns there.
    fn walk(&self, rays: &[Ray], mut pending: Vec<usize>, p: [f64; 2], g: [f64; 2], field: &dyn Heightfield, out: &mut [Hit]) {
        if pending.is_empty() {
            return;
        }
        let (lo, hi) = field.bounds();
        if (0..2).any(|a| hi[a] <= lo[a]) {
            return;
        }
        let along = |q: [f64; 2]| (q[0] - p[0]) * g[0] + (q[1] - p[1]) * g[1];
        let ground = |r: &Ray| [r.origin[0] as f64, r.origin[2] as f64];
        let first = pending.iter().map(|&i| along(ground(&rays[i]))).fold(f64::INFINITY, f64::min);
        // The part of the line over the heightfield's box (a cell of margin each side).
        let (mut a, mut b) = (first, f64::INFINITY);
        for k in 0..2 {
            let (l, h) = (lo[k] as f64 - 1.0, hi[k] as f64 + 1.0);
            if g[k] == 0.0 {
                if p[k] < l || p[k] > h {
                    return;
                }
                continue;
            }
            let (ta, tb) = ((l - p[k]) / g[k], (h - p[k]) / g[k]);
            a = a.max(ta.min(tb));
            b = b.min(ta.max(tb));
        }
        if a > b {
            return;
        }
        // Each pixel's nearest hit so far and how far along the line it lies.
        let mut best: Vec<Option<(Hit, f64)>> = vec![None; rays.len()];
        cells_along(p, g, a, b, |cell, s| {
            // A ray strays a little from the line, so the cells around are met too; a hit
            // more than two cells behind the line's entry here cannot be beaten any more.
            pending.retain(|&i| match best[i] {
                Some((hit, at)) if at < s - 2.0 => {
                    out[i] = hit;
                    false
                }
                _ => true,
            });
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (x, z) = (cell[0] + dx, cell[1] + dz);
                    let Some(col) = field.column(x, z) else { continue };
                    for &i in &pending {
                        let r = &rays[i];
                        if let Some(hit) = meet(r, x, z, col, self.tmax)
                            && best[i].is_none_or(|(b, _)| hit.t < b.t)
                        {
                            let q = [(r.origin[0] + hit.t * r.dir[0]) as f64, (r.origin[2] + hit.t * r.dir[2]) as f64];
                            best[i] = Some((hit, along(q)));
                        }
                    }
                }
            }
            !pending.is_empty()
        });
        for i in pending {
            if let Some((hit, _)) = best[i] {
                out[i] = hit;
            }
        }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let field: &heightfield::Value = io.input(1);
        let screen = io.screen;
        let (w, h) = (screen.w as usize, screen.h as usize);
        let mut values = vec![Hit::MISS; w * h];
        let mut col = vec![Hit::MISS; h];
        for c in 0..screen.w {
            col.fill(Hit::MISS);
            self.column(&**cam, &**field, c, screen, &mut col);
            for (y, hit) in col.iter().enumerate() {
                values[y * w + c as usize] = *hit;
            }
        }
        io.put::<field::Value<Hit>>(0, Arc::new(Field { screen, values }));
    }
}

fn columns(screen: Screen) -> usize {
    screen.w as usize
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc };
    Component {
        doc: "The nearest heightfield column hit through each pixel, marched once per screen column front to back.",
        inputs: vec![camera::port("camera"), heightfield::port("heightfield")],
        outputs: vec![field::port::<Hit>("hits")],
        knobs: vec![
            knob("tmax", 1000.0, "how far rays go"),
            knob("tilt", 0.0, "cameras whose screen columns are not vertical planes: 0 refused (exact), 1 rays projected into the column's plane"),
        ],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid { extent: columns },
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Unique) }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { tmax: k.get("tmax") as f32, project: k.get("tilt") >= 0.5 }),
        code: vec![],
    }
}
