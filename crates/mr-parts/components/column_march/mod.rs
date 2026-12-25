//! A column march over a heightfield: one call per column of the screen. The column's rays are
//! taken as lying in one vertical plane; the call walks the heightfield's cells along that
//! plane's ground line front to back, meets each still uncovered pixel's ray with the columns
//! it passes, and stops a pixel at its nearest hit (the y-buffer: covered pixels drop out).
//! Each pixel is written once (a scatter, unique); nothing hit: `Hit::miss(gives)`.
//!
//! Only a camera whose screen columns are vertical planes (eye level, looking up or down by lens
//! shift) gives exact images. The knob `tilt` says what to do with other cameras: `0` (exact)
//! refuses them openly, the frame failing with the reason on every API (its camera input
//! states the region `camera::level`, its tolerance the knob `in_plane`); `1` (project) moves every ray of a column into the vertical plane of its
//! column, keeping its slope, as classic voxel-space renderers do.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    field,
    heightfield::{self, Column, Heightfield},
    ray_query::{self, Held, Hit, Members, laid},
    camera_data::{self, View},
};
use mr_core::{Access, Combine, Component, Declare, Domain, DynNode, FnDecl, InPort, Io, KnobDecl, Mode, Out, OutPort, Ray};

pub struct Node {
    /// Its ports.
    p: Ports,
    tmax: f32,
    project: bool,
    /// How far a ray may stray from its column's plane in exact mode.
    in_plane: f32,
    /// The parts its hits hold.
    held: u32,
}

/// Where `ray` first meets the solid box of the column at `(x, z)`, within `0..=tmax`: the same
/// slab test as the reference walk's, over the whole column.
#[inline]
fn meet<O: Members>(ray: &Ray, x: i32, z: i32, col: Column, tmax: f32, gives: O) -> Option<Hit<O>> {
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
    let y = match axis {
        Some(a) => {
            match a {
                1 if ray.dir[1] < 0.0 => col.top,
                1 => col.bottom,
                _ => ((ray.origin[1] + t0 * ray.dir[1]).floor() as i32).clamp(col.bottom, col.top),
            }
        }
        None => (ray.origin[1].floor() as i32).clamp(col.bottom, col.top),
    };
    Some(Hit::of(gives, t0, [x, y, z], col.material).orientation(|| ray_query::face(axis, ray.dir)))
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
    fn column<O: Members, C: Camera + ?Sized, H: Heightfield + ?Sized>(&self, cam: &C, field: &H, c: u32, screen: [u32; 2], out: &mut [Hit<O>], gives: O) {
        let mut rays = camera::column(cam, c, screen);
        let Some((g, o0)) = camera::column_plane(&rays) else { return };
        let n = [-g[1], g[0]];
        let off = |r: &Ray| (r.origin[0] - o0[0]) as f64 * n[0] + (r.origin[2] - o0[2]) as f64 * n[1];
        if self.project {
            for r in &mut rays {
                let (o, along) = (off(r), r.dir[0] as f64 * g[0] + r.dir[2] as f64 * g[1]);
                r.origin[0] -= (o * n[0]) as f32;
                r.origin[2] -= (o * n[1]) as f32;
                let d = [g[0] * along, r.dir[1] as f64, g[1] * along];
                let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                r.dir = d.map(|v| (v / l) as f32);
            }
        } else if camera::off_plane(&rays, self.in_plane).is_some() {
            mr_core::refuse(refusal(c));
        }
        // Rays going forward along the ground line, and those going back (and straight up or
        // down: either), each walked their own way.
        let (forward, back): (Vec<usize>, Vec<usize>) = (0..rays.len()).partition(|&i| {
            rays[i].dir[0] as f64 * g[0] + rays[i].dir[2] as f64 * g[1] >= 0.0
        });
        for (pixels, g) in [(forward, g), (back, [-g[0], -g[1]])] {
            self.walk(&rays, pixels, [o0[0] as f64, o0[2] as f64], g, field, out, gives);
        }
    }

    /// Walks the cells along the line from `p` along `g`, front to back, meeting the rays of
    /// `pixels` (all going that way) with the columns there.
    #[allow(clippy::too_many_arguments)]
    fn walk<O: Members, H: Heightfield + ?Sized>(&self, rays: &[camera::Cast], mut pending: Vec<usize>, p: [f64; 2], g: [f64; 2], field: &H, out: &mut [Hit<O>], gives: O) {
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
        let mut best: Vec<Option<(Hit<O>, f64)>> = vec![None; rays.len()];
        cells_along(p, g, a, b, |cell, s| {
            // A ray strays a little from the line, so the cells around are met too; a hit
            // more than two cells behind the line's entry here cannot be beaten any more.
            pending.retain(|&i| match best[i] {
                Some((hit, at)) if at < s - 2.0 => {
                    out[i] = hit.placed(&rays[i]);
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
                        if let Some(hit) = meet(r, x, z, col, self.tmax, gives)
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
                out[i] = hit.placed(&rays[i]);
            }
        }
    }
}

/// Why the march refuses screen column `c` in exact mode, on every API.
fn refusal(c: u32) -> String {
    format!(
        "column_march: the rays of screen column {c} are not in one vertical plane: the camera is not level, \
         outside the region its exact mode (tilt=0) accepts; use a level camera with lens shift, or tilt=1 (project)"
    )
}

/// The same in WGSL, one call per screen column. The column's pixels going each way along the
/// ground line are walked in chunks of `$self.CHUNK` pixels, the knob `chunk` (a call's memory is fixed), each chunk with
/// its own walk; a pixel's hit is the same as in one walk of all. A column refused in exact mode
/// marks its refusal in binding 0 (one more than the column; nothing can stop a GPU call), read
/// at the unit's end ([`DynNode::refused`]).
const WGSL: &str = concat!("
@group(0) @binding($bind.0) var<storage, read_write> $self.refused: array<u32, 1>;
const $self.CHUNK: u32 = max(1u, u32($knob.chunk));
fn $self.meet(r: Ray, x: i32, z: i32, col: Column, tmax: f32) -> $type.hits {
    let lo = vec3<f32>(f32(x), f32(col.bottom), f32(z));
    let hi = vec3<f32>(f32(x) + 1.0, f32(col.top) + 1.0, f32(z) + 1.0);
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        let o = r.origin[a];
        let d = r.dir[a];
        if (d == 0.0) {
            if (o < lo[a] || o >= hi[a]) { return $type.hits(); }
            continue;
        }
        let ta = (lo[a] - o) / d;
        let tb = (hi[a] - o) / d;
        var near = tb;
        var far = ta;
        if (ta < tb) { near = ta; far = tb; }
        if (near > t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    if (t0 > t1) { return $type.hits(); }
$holds hits.orientation
    var n = vec3<f32>(0.0);
$end
    var y = floor_within(r.origin.y, col.bottom, col.top);
    if (axis >= 0) {
$holds hits.orientation
        n[axis] = select(1.0, -1.0, r.dir[axis] > 0.0);
$end
        if (axis == 1) {
            y = select(col.bottom, col.top, r.dir.y < 0.0);
        } else {
            y = floor_within(r.origin.y + t0 * r.dir.y, col.bottom, col.top);
        }
    }
    var h: $type.hits;
    h.t = t0; h.cx = x; h.cy = y; h.cz = z; h.material = col.material;
$holds hits.orientation
    h.nx = n.x; h.ny = n.y; h.nz = n.z;
$end
    return h;
}
// The hit `found` along `ray` (of a frame `screen` large) written to pixel `i`, the place on the
// face and the footprint given where asked.
fn $self.put(i: u32, ray: Ray, found: $type.hits, screen: vec2<u32>) {
    var h = found;
", ray_query::placed_wgsl!("h"), "
    $scatter.hits(i, 0.0, h);
}
// The ray through pixel (c, y), projected into the plane through o0 along g if asked.
fn $self.ray(c: u32, y: u32, screen: vec2<u32>, o0: vec3<f32>, g: vec2<f32>) -> Ray {
    var r = $camera.ray(vec2<u32>(c, y), screen);
    if ($knob.tilt >= 0.5) {
        let n = vec2<f32>(-g.y, g.x);
        let off = dot(r.origin.xz - o0.xz, n);
        let along = dot(r.dir.xz, g);
        r.origin.x -= off * n.x;
        r.origin.z -= off * n.y;
        let d = vec3<f32>(g.x * along, r.dir.y, g.y * along);
        r.dir = d / sqrt(dot(d, d));
    }
    return r;
}
fn $self.hits(px: vec2<u32>, extent: vec2<u32>) {
    let c = px.x;
    let view = $any.view(0u);
    let screen = vec2<u32>(view.w, view.h);
    let h = screen.y;
    let tmax = f32($knob.tmax);
    // The ground direction of the column's plane: that of its most horizontal ray.
    var widest = vec3<f32>(0.0);
    var flat = -1.0;
    for (var y = 0u; y < h; y++) {
        let d = $camera.ray(vec2<u32>(c, y), screen).dir;
        let f = length(d.xz);
        if (f >= flat) { flat = f; widest = d; }
    }
    var g = vec2<f32>(1.0, 0.0);
    if (flat > 0.0) { g = widest.xz / flat; }
    let n = vec2<f32>(-g.y, g.x);
    let o0 = $camera.ray(vec2<u32>(c, 0u), screen).origin;
    if ($knob.tilt < 0.5) {
        let in_plane = f32($knob.in_plane);
        let room = in_plane * (1.0 + abs(o0.x) + abs(o0.y) + abs(o0.z));
        for (var y = 0u; y < h; y++) {
            let r = $camera.ray(vec2<u32>(c, y), screen);
            if (abs(dot(r.dir.xz, n)) > in_plane || abs(dot(r.origin.xz - o0.xz, n)) > room) {
                $self.refused[0] = c + 1u;
                return;
            }
        }
    }
    let bmin = $heightfield.bounds_min();
    let bmax = $heightfield.bounds_max();
    for (var way = 0u; way < 2u; way++) {
        let gw = select(g, -g, way == 1u);
        // Whether pixel y goes this way; where along the line the first of them starts.
        var first = FAR;
        for (var y = 0u; y < h; y++) {
            let r = $self.ray(c, y, screen, o0, g);
            if ((dot(r.dir.xz, g) >= 0.0) == (way == 0u)) { first = min(first, dot(r.origin.xz - o0.xz, gw)); }
        }
        var next_y = 0u;
        while (next_y < h) {
            var rays: array<Ray, $self.CHUNK>;
            var ys: array<u32, $self.CHUNK>;
            var best: array<$type.hits, $self.CHUNK>;
            var at: array<f32, $self.CHUNK>;
            var live: array<bool, $self.CHUNK>;
            var m = 0u;
            while (next_y < h && m < $self.CHUNK) {
                let r = $self.ray(c, next_y, screen, o0, g);
                if ((dot(r.dir.xz, g) >= 0.0) == (way == 0u)) {
                    rays[m] = r;
                    ys[m] = next_y;
                    best[m] = $type.hits();
                    live[m] = true;
                    m++;
                }
                next_y++;
            }
            var left = m;
            // The part of the line over the heightfield's box (a cell of margin each side).
            var a = first;
            var b = FAR;
            var none = any(bmax <= bmin);
            for (var k = 0; k < 2; k++) {
                let l = f32(bmin[k]) - 1.0;
                let hk = f32(bmax[k]) + 1.0;
                let p = o0.xz[k];
                if (gw[k] == 0.0) {
                    if (p < l || p > hk) { none = true; }
                    continue;
                }
                let ta = (l - p) / gw[k];
                let tb = (hk - p) / gw[k];
                a = max(a, min(ta, tb));
                b = min(b, max(ta, tb));
            }
            if (a > b) { none = true; }
            if (!none) {
                let q = o0.xz + gw * a;
                var cell = vec2<i32>(floor(q));
                let step = select(vec2<i32>(-1), vec2<i32>(1), gw > vec2<f32>(0.0));
                var next = vec2<f32>(FAR);
                var delta = vec2<f32>(FAR);
                for (var k = 0; k < 2; k++) {
                    if (gw[k] != 0.0) {
                        next[k] = a + (f32(cell[k]) + select(0.0, 1.0, gw[k] > 0.0) - q[k]) / gw[k];
                        delta[k] = 1.0 / abs(gw[k]);
                    }
                }
                var s = a;
                while (s <= b && left > 0u) {
                    // A hit more than two cells behind the line's entry here cannot be beaten.
                    for (var k = 0u; k < m; k++) {
                        if (live[k] && best[k].material != 0u && at[k] < s - 2.0) {
                            $self.put(ys[k] * screen.x + c, rays[k], best[k], screen);
                            live[k] = false;
                            left--;
                        }
                    }
                    if (left == 0u) { break; }
                    for (var dz = -1; dz <= 1; dz++) {
                        for (var dx = -1; dx <= 1; dx++) {
                            let x = cell.x + dx;
                            let z = cell.y + dz;
                            let col = $heightfield.column(x, z);
                            if (col.material == 0u) { continue; }
                            for (var k = 0u; k < m; k++) {
                                if (!live[k]) { continue; }
                                let hit = $self.meet(rays[k], x, z, col, tmax);
                                if (hit.material != 0u && (best[k].material == 0u || hit.t < best[k].t)) {
                                    best[k] = hit;
                                    at[k] = dot(rays[k].origin.xz + hit.t * rays[k].dir.xz - o0.xz, gw);
                                }
                            }
                        }
                    }
                    var axis = 1;
                    if (next.x < next.y) { axis = 0; }
                    s = next[axis];
                    cell[axis] += step[axis];
                    next[axis] += delta[axis];
                }
            }
            for (var k = 0u; k < m; k++) {
                if (live[k]) { $self.put(ys[k] * screen.x + c, rays[k], best[k], screen); }
            }
        }
    }
}
");

/// Screen column `px[0]` marched: each of its pixels' hits (a miss where none) scattered there,
/// for scalar code built together (camera and heightfield compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, H: Heightfield + ?Sized>(
    node: &Node,
    px: [u32; 2],
    _: [u32; 2],
    cam: &C,
    field: &H,
    size: &View,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
    (_, gives): (I, O),
) {
    let (c, screen) = (px[0], [size.w, size.h]);
    let mut col = vec![Hit::miss(gives); screen[1] as usize];
    node.column(cam, field, c, screen, &mut col, gives);
    hits.extend(col.into_iter().enumerate().map(|(y, hit)| (y as u32 * screen[0] + c, 0.0, hit)));
}
ray_query::holdings!(hits<C: Camera, H: Heightfield>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, field: &H, size: &View, hits: &mut Vec<(u32, f32, Hit<O>)>); sets);

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let p = self.p;
        let cam: &camera::Value = io.read(p.camera);
        let field: &heightfield::Value = io.read(p.heightfield);
        let size: &View = io.read(p.view);
        let (w, h) = (size.w as usize, size.h as usize);
        let mut values = vec![Hit::miss(held); w * h];
        let mut landed = vec![];
        for c in 0..size.w {
            hits(self, [c, 0], [size.w, 1], &**cam, &**field, size, &mut landed, (held, held));
            for (k, _, hit) in landed.drain(..) {
                values[k as usize] = hit;
            }
        }
        io.write::<laid::Value>(p.hits, Arc::new(laid::HitField::of(held.bits(), &values)));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.run(io)
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![0]]
    }
    fn refusal_reads(&self) -> Vec<usize> {
        if self.project { vec![] } else { vec![0] }
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        let marked = read(0)[0];
        (marked != 0).then(|| refusal(marked - 1))
    }
}

/// Its ports and its one function, declared once: what its facts and its code name them by.
#[derive(Clone, Copy)]
struct Ports {
    camera: InPort,
    heightfield: InPort,
    view: InPort,
    hits: OutPort,
}

impl Ports {
    fn declare(d: &mut Declare) -> Ports {
        let camera = d.input(camera::port("camera").within(camera::level("in_plane"), &[("tilt", 0.0)]));
        let heightfield = d.input(heightfield::port("heightfield"));
        let view = d.input(camera_data::port("view"));
        let hits = d.output(ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)));
        d.function(FnDecl {
            reads: vec![camera.read(Access::Calls), heightfield.read(Access::Calls), view.read(Access::AtAny)],
            writes: vec![hits.write(Out::Scatter(Combine::Unique, view.extent(&camera_data::PIXELS)))],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Grid(view.extent(&camera_data::COLUMNS)))
        });
        Ports { camera, heightfield, view, hits }
    }
}

pub type Is<'s> = crate::nodes::height_hits::HeightHits<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    Component {
        knobs: vec![
            knob("tmax", 1000.0, "how far rays go"),
            knob("chunk", 32.0, "pixels of a screen column walked together on the GPU (at least 1; the image is the same, the call's memory and the walks' number differ)"),
            knob("in_plane", camera::IN_PLANE as f64, "how far a ray may stray from the vertical plane of its screen column and count as in it, in units of its direction and of the world (tilt 0)"),
            KnobDecl {
                name: "tilt",
                default: Some(0.0),
                doc: "cameras whose screen columns are not vertical planes: 0 refused (exact), 1 rays projected into the column's plane",
                modes: &[Mode { value: 0.0, name: "exact" }, Mode { value: 1.0, name: "project" }],
                ..Default::default()
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "technique")],
        // With `tilt` project a ray moved into its column's plane meets other cells than the
        // ray cast (exact with `tilt` exact, its records hold that).
        loss: mr_core::Loss::Design,
        ..Component::declared(
            "The nearest heightfield column hit through each pixel, marched once per screen column front to back.",
            Ports::declare,
            |k, p| Box::new(Node { p, tmax: k.get("tmax") as f32, project: k.get("tilt") >= 0.5, in_plane: k.get("in_plane") as f32, held: ray_query::held_out(k, p.hits.index()) }),
        )
    }
}
