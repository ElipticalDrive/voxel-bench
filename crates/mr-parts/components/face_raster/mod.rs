//! Faces drawn into a frame of the size given: each face is intersected exactly with the ray of every pixel
//! the camera bounds it to, and the nearest hit per pixel wins (a scatter). Back faces are
//! skipped. Nothing hit: `Hit::MISS`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
    camera_data,
};
use mr_core::{Extent, Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// Where the ray through `px` meets `face` from its front, if within `tmax`.
#[inline]
fn meet<O: Set, C: Camera + ?Sized>(cam: &C, face: &Face, px: [u32; 2], screen: [u32; 2], tmax: f32) -> Option<Hit<O>> {
    let a = face.axis();
    let n = face.normal[a] as f32;
    let ray = cam.ray(px, screen);
    let d = ray.dir[a];
    if d * n >= 0.0 {
        return None;
    }
    let plane = (face.cell[a] + (n > 0.0) as i32) as f32;
    let t = (plane - ray.origin[a]) / d;
    if !(0.0..=tmax).contains(&t) {
        return None;
    }
    for b in [(a + 1) % 3, (a + 2) % 3] {
        let lo = face.cell[b] as f32;
        if !faces::within(plane - ray.origin[a], d, lo - ray.origin[b], lo + 1.0 - ray.origin[b], ray.dir[b]) {
            return None;
        }
    }
    Some(Hit::new(t, face.cell, face.material).orientation(|| face.normal.map(f32::from)))
}

/// The face's four corners.
fn corners(face: &Face) -> [[f32; 3]; 4] {
    let a = face.axis();
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let base = face.cell.map(|v| v as f32);
    let plane = base[a] + (face.normal[a] > 0) as i32 as f32;
    [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|[u, v]| {
        let mut p = base;
        p[a] = plane;
        p[b] += u;
        p[c] += v;
        p
    })
}

/// The same in WGSL, one call per face.
const WGSL: &str = "
fn $self.hits(i: u32, count: u32, screen: vec2<u32>, face: Face) {
    let cell = vec3<i32>(face.cx, face.cy, face.cz);
    let normal = vec3<i32>(face.nx, face.ny, face.nz);
    var a = 0u;
    if (normal.y != 0) { a = 1u; } else if (normal.z != 0) { a = 2u; }
    let b = (a + 1u) % 3u;
    let c = (a + 2u) % 3u;
    let n = f32(normal[a]);
    let plane = f32(cell[a] + select(0, 1, n > 0.0));
    var lo = vec3<f32>(cell);
    var hi = lo + vec3<f32>(1.0);
    lo[a] = plane;
    hi[a] = plane;
    let tmax = f32($knob.tmax);
    let r = $camera.bounds(lo, hi, screen);
    for (var y = r.y; y < r.w; y++) {
        for (var x = r.x; x < r.z; x++) {
            let ray = $camera.ray(vec2<u32>(x, y), screen);
            let d = ray.dir[a];
            if (d * n >= 0.0) { continue; }
            let t = (plane - ray.origin[a]) / d;
            if (!(t >= 0.0 && t <= tmax)) { continue; }
            // Within the square, by products (the edge type's test, its sign known: -n).
            let w = -n * (plane - ray.origin[a]);
            let pb = w * ray.dir[b];
            let pc = w * ray.dir[c];
            let e = -n * d;
            if (!(pb >= (lo[b] - ray.origin[b]) * e && pb <= (hi[b] - ray.origin[b]) * e)) { continue; }
            if (!(pc >= (lo[c] - ray.origin[c]) * e && pc <= (hi[c] - ray.origin[c]) * e)) { continue; }
            var h: $type.hits;
            h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = face.material;
$holds hits.orientation
            h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
            $scatter.hits(y * screen.x + x, t, h);
        }
    }
}
";

/// Face `face` drawn into the `screen`: each pixel it is met through from its front, with the
/// distance and the hit, for scalar code built together (the camera compiled in where the build
/// gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    face: &Face,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let [x0, y0, x1, y1] = cam.bounds(&corners(face), screen);
    for y in y0..y1 {
        for x in x0..x1 {
            if let Some(hit) = meet(cam, face, [x, y], screen, node.tmax) {
                hits.push((y * screen[0] + x, hit.t, hit));
            }
        }
    }
}
ray_query::holdings!(hits<C: Camera>(node: &Node, i: u32, count: u32, screen: [u32; 2], cam: &C,
    face: &Face, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let faces: &faces::Value = io.input(1);
        let screen = io.extent;
        let size = screen[0] as usize * screen[1] as usize;
        let mut near = vec![f32::INFINITY; size];
        let mut values = vec![Hit::<O>::MISS; size];
        let mut landed = vec![];
        let count = faces.len() as u32;
        for (i, face) in faces.iter().enumerate() {
            hits(self, i as u32, count, screen, &**cam, face, &mut landed);
            // The nearest wins, of equally near ones the first.
            for (k, t, hit) in landed.drain(..) {
                if t < near[k as usize] {
                    (near[k as usize], values[k as usize]) = (t, hit);
                }
            }
        }
        io.put::<field::Value<Hit<O>>>(0, Arc::new(Field { values }));
        if io.wants_keys(0) {
            io.put_keys(0, &near.iter().map(|&t| t.is_finite().then_some(t)).collect::<Vec<_>>());
        }
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 2, shape: camera_data::pixels }) }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 1 })
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The nearest front face hit through each pixel, faces scattered into the screen.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
