//! Triangles drawn into a frame of the size given: each triangle is met with the ray of every
//! pixel the camera bounds it to (Möller and Trumbore: the ray's barycentric coordinates, edges
//! included, decided before any division; where one is within its rounding of an edge, decided
//! exactly by [`triangles::sides`]), and the nearest hit per pixel wins by the computed t (a
//! scatter; of equal ones the first drawn in scalar code, any on the GPU, so of triangles met
//! at one distance any, as t rounds). Seen from both sides. A hit names the cell just behind
//! its point along the ray ([`ray_query::BEHIND`]) and the triangle's orientation turned
//! towards the ray. Nothing hit: `Hit::MISS`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Set},
    triangles::{self, Triangle, meet},
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// The same in WGSL, one call per triangle.
const WGSL: &str = "
fn $self.hits(i: u32, count: u32, screen: vec2<u32>, tri: Triangle) {
    let a = vec3<f32>(tri.ax, tri.ay, tri.az);
    let b = vec3<f32>(tri.bx, tri.by, tri.bz);
    let c = vec3<f32>(tri.cx, tri.cy, tri.cz);
    let tmax = f32($knob.tmax);
    let r = $camera.bounds(min(a, min(b, c)), max(a, max(b, c)), screen);
    let prepared = triangle_prepare(a, b, c);
    for (var y = r.y; y < r.w; y++) {
        for (var x = r.x; x < r.z; x++) {
            let ray = $camera.ray(vec2<u32>(x, y), screen);
            let o = ray.origin;
            let d = ray.dir;
            let met = triangle_meet_prepared(prepared, o, d, tmax);
            if (met.x < 0.0) { continue; }
            let t = met.x;
            // The edge type's cell of a hit: the point 1/1024 past it.
            let behind = (1.0 / 1024.0) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
            let cell = vec3<i32>(floor(o + d * t + d * behind));
            var h: $type.hits;
            h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = tri.material;
$holds hits.orientation
            let n = triangle_cross(prepared.e1, prepared.e2);
            let l = sqrt(n.x * n.x + n.y * n.y + n.z * n.z);
            let m = n / select(-l, l, met.y > 0.0);
            h.nx = m.x; h.ny = m.y; h.nz = m.z;
$end
            $scatter.hits(y * screen.x + x, t, h);
        }
    }
}
";

/// Triangle `tri` drawn into the `screen`: each pixel whose ray meets it, with the distance and
/// the hit, for scalar code built together (the camera compiled in where the build gives it as
/// its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    tri: &Triangle,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let [x0, y0, x1, y1] = cam.bounds(&tri.corners, screen);
    let prepared = meet::prepare(tri);
    for y in y0..y1 {
        for x in x0..x1 {
            let ray = cam.ray([x, y], screen);
            let met = meet::meet_prepared(&prepared, ray.origin, ray.dir, node.tmax);
            if let Some((t, facing)) = met {
                let hit = Hit::new(t, ray_query::cell_behind(&ray, t, ray_query::BEHIND), tri.material).orientation(|| {
                    triangles::orientation32(meet::normal(tri), facing)
                });
                hits.push((y * screen[0] + x, t, hit));
            }
        }
    }
}
ray_query::holdings!(hits<C: Camera>(node: &Node, i: u32, count: u32, screen: [u32; 2], cam: &C,
    tri: &Triangle, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl ray_query::Holding for Node {
    fn run<O: Set>(&mut self, io: &mut Io) {
        let cam: &camera::Value = io.input(1);
        let tris: &triangles::Value = io.input(0);
        let screen = io.extent;
        let size = screen[0] as usize * screen[1] as usize;
        let mut near = vec![f32::INFINITY; size];
        let mut values = vec![Hit::<O>::MISS; size];
        let mut landed = vec![];
        let count = tris.len() as u32;
        for (i, tri) in tris.iter().enumerate() {
            hits(self, i as u32, count, screen, &**cam, tri, &mut landed);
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

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 2, shape: camera_data::pixels }) }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 0 })
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower wins (the
            // scatter states its tie: of equal t the first drawn in scalar code, any on the GPU).
            // Edges are its own (closed), not stated as kept: camera rays meet edges too rarely
            // for the check to tell closed from open.
            keeps: [("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "The nearest triangle hit through each pixel, triangles scattered into the screen.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
