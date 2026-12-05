//! Points splatted into a frame of the size given: each point is tested against the ray of
//! every pixel the camera bounds its cube (side `size` about the centre) to, as `pixel_points`
//! tests them (covered when the ray's closest approach to the centre lies in the cube), and the
//! nearest per pixel wins (a scatter), of equally near ones the first. Nothing hit:
//! `Hit::MISS`. Lossy against rays at the faces of cubes, as `pixel_points` states.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    points::{self, Point},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// Where the ray from `o` along `d` covers `p`, if it does: the distance of the closest
/// approach and the normal of the face the main axis of the ray runs against.
pub fn cover(p: &Point, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, [i8; 3])> {
    let dd: f32 = d.iter().map(|v| v * v).sum();
    if dd == 0.0 {
        return None;
    }
    let t = (0..3).map(|a| (p.centre[a] - o[a]) * d[a]).sum::<f32>() / dd;
    if !(0.0..=tmax).contains(&t) {
        return None;
    }
    if (0..3).any(|a| (o[a] + t * d[a] - p.centre[a]).abs() > p.size / 2.0) {
        return None;
    }
    let a = (0..3).fold(0, |m, a| if d[a].abs() > d[m].abs() { a } else { m });
    let mut normal = [0i8; 3];
    normal[a] = if d[a] > 0.0 { -1 } else { 1 };
    Some((t, normal))
}

/// The cube's eight corners.
fn corners(p: &Point) -> [[f32; 3]; 8] {
    let h = p.size / 2.0;
    [0, 1, 2, 3, 4, 5, 6, 7].map(|k| [0, 1, 2].map(|a| p.centre[a] + if k >> a & 1 == 1 { h } else { -h }))
}

/// The same in WGSL, one call per point.
const WGSL: &str = "
fn $self.hits(i: u32, count: u32, screen: vec2<u32>, p: Point) {
    let centre = vec3<f32>(p.cx, p.cy, p.cz);
    let h = p.size / 2.0;
    let tmax = f32($knob.tmax);
    let r = $camera.bounds(centre - vec3<f32>(h), centre + vec3<f32>(h), screen);
    for (var y = r.y; y < r.w; y++) {
        for (var x = r.x; x < r.z; x++) {
            let ray = $camera.ray(vec2<u32>(x, y), screen);
            let dd = dot(ray.dir, ray.dir);
            if (dd == 0.0) { continue; }
            let t = dot(centre - ray.origin, ray.dir) / dd;
            if (!(t >= 0.0 && t <= tmax)) { continue; }
            let q = abs(ray.origin + t * ray.dir - centre);
            if (q.x > h || q.y > h || q.z > h) { continue; }
            var a = 0u;
            if (abs(ray.dir.y) > abs(ray.dir[a])) { a = 1u; }
            if (abs(ray.dir.z) > abs(ray.dir[a])) { a = 2u; }
            var n = vec3<f32>(0.0);
            n[a] = select(1.0, -1.0, ray.dir[a] > 0.0);
            var hit: $type.hits;
            hit.t = t;
            hit.cx = i32(floor(centre.x)); hit.cy = i32(floor(centre.y)); hit.cz = i32(floor(centre.z));
            hit.material = p.material;
$holds hits.orientation
            hit.nx = n.x; hit.ny = n.y; hit.nz = n.z;
$end
            $scatter.hits(y * screen.x + x, t, hit);
        }
    }
}
";

/// Point `point` splatted into the `screen`: each pixel it covers, with the distance and the
/// hit, for scalar code built together (the camera compiled in where the build gives it as its
/// provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    point: &Point,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let [x0, y0, x1, y1] = cam.bounds(&corners(point), screen);
    for y in y0..y1 {
        for x in x0..x1 {
            let ray = cam.ray([x, y], screen);
            if let Some((t, n)) = cover(point, ray.origin, ray.dir, node.tmax) {
                let hit = Hit::new(t, point.cell(), point.material).orientation(|| n.map(f32::from));
                hits.push((y * screen[0] + x, t, hit));
            }
        }
    }
}
ray_query::holdings!(hits<C: Camera>(node: &Node, i: u32, count: u32, screen: [u32; 2], cam: &C,
    point: &Point, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &points::Value = io.input(1);
        let screen = io.extent;
        let size = screen[0] as usize * screen[1] as usize;
        let mut near = vec![f32::INFINITY; size];
        let mut values = vec![Hit::<O>::MISS; size];
        let mut landed = vec![];
        let count = set.len() as u32;
        for (i, point) in set.iter().enumerate() {
            hits(self, i as u32, count, screen, &**cam, point, &mut landed);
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
        inputs: vec![camera::port("camera"), points::port("points"), camera_data::port("view")],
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
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The nearest point covering each pixel, points splatted into the screen.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
