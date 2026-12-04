//! Shading with sunlight, one shadow ray and a few occlusion rays per hit (subtype `light`
//! `occluded`): a miss shows the sky; a hit's colour is the material's colour times the light
//! on the face's side times the share of the occlusion rays meeting nothing, plus the
//! material's colour times the sun's strength times n . toward where that is above 0 and a ray
//! from the hit point towards the sun meets nothing up to t = 1000. Occlusion rays: the first
//! `rays` of the eight cube diagonals, each turned to the face's side, reaching t = 2 (in units
//! of the diagonal); a hit with no orientation is unoccluded. The hit point: the camera's ray
//! at the hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query
//! read as one of plain hits) and built together by its element function (per holding of its
//! hits and of its query); WGSL calling the query as primary rays do.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Orientation, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};
use crate::image::Rgb;

/// How far the hit point is moved off the face, along its orientation.
const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
const TMAX: f32 = 1000.0;

/// How far an occlusion ray goes, in units of its direction (a cube's diagonal, length sqrt 3).
const REACH: f32 = 2.0;

/// Diagonal `i` (0 to 7): per axis x, y, z, -1 where bit 0, 1, 2 of `i` is set, else 1.
fn diagonal(i: u32) -> [f32; 3] {
    [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 })
}

/// The colour of hit `h`, met along `ray`, by `rays` occlusion rays of a query of hits holding
/// `I` (none of its parts read).
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q, rays: u32) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let c = materials::colour(list, h.material);
    let n = h.part::<Orientation>();
    let side = l.side(n);
    let d = sun.toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
    let mut direct = 0.0;
    if facing > 0.0 && query.cast(&Ray { origin, dir: d }, TMAX).is_none() {
        direct = facing;
    }
    let mut share = 1.0;
    if n != [0.0; 3] {
        let free = (0..rays)
            .filter(|&i| {
                let e = diagonal(i);
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
                query.cast(&Ray { origin, dir }, REACH).is_none()
            })
            .count();
        share = free as f32 / rays as f32;
    }
    [0, 1, 2].map(|k| c[k] * side * share + c[k] * sun.strength[k] * direct)
}

/// The same per pixel, in WGSL.
const WGSL: &str = "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
    // The side the orientation looks most towards (Lights::side).
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    let neg = n[axis] < 0.0;
    var side = select(l.xp, l.xn, neg);
    if (axis == 1) { side = select(l.yp, l.yn, neg); }
    if (axis == 2) { side = select(l.zp, l.zn, neg); }
    if (all(n == vec3<f32>(0.0))) { side = l.yp; }
    let s = $any.sun(0u);
    let d = vec3<f32>(s.dx, s.dy, s.dz);
    let facing = n.x * d.x + n.y * d.y + n.z * d.z;
    let r = $camera.ray(px, screen);
    let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
    var direct = 0.0;
    if (facing > 0.0) {
        let q = $query.cast(Ray(origin, d), 1000.0);
        if (q.material == 0u) { direct = facing; }
    }
    var share = 1.0;
    if (any(n != vec3<f32>(0.0))) {
        let rays = clamp(u32($knob.rays), 1u, 8u);
        var free = 0u;
        for (var i = 0u; i < rays; i++) {
            // Diagonal i: -1 on each axis whose bit of i is set, turned to the face's side.
            var e = vec3<f32>(1.0);
            if ((i & 1u) != 0u) { e.x = -1.0; }
            if ((i & 2u) != 0u) { e.y = -1.0; }
            if ((i & 4u) != 0u) { e.z = -1.0; }
            if (n.x * e.x + n.y * e.y + n.z * e.z < 0.0) { e = -e; }
            let q = $query.cast(Ray(origin, e), 2.0);
            if (q.material == 0u) { free += 1u; }
        }
        share = f32(free) / f32(rays);
    }
    return Rgb(m.r * side * share + m.r * s.r * direct, m.g * side * share + m.g * s.g * direct, m.b * side * share + m.b * s.b * direct);
}
";

/// The node; its field: the parts its hits hold.
pub struct Node(u32, u32);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, sun, query, node.1)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let sun: Sunlight = *io.input::<Sunlight>(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let (extent, rows, rays) = (io.extent, io.rows, self.1);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, &sun, &*query, rays));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION),
            camera_data::port("view"),
            materials::port("materials"),
            lights::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl { name: "rays", default: 4.0, doc: "how many occlusion rays per hit (1 to 8)", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
                Read::Input { input: 5, how: Access::Calls },
                Read::Input { input: 6, how: Access::Calls },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits", "query")),
        ],
        meta: &[("is", "technique"), ("light", "occluded")],
        ..Component::new(
            "The material's colour times the side's light times the share of free occlusion rays, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_in(k, 0), (k.get("rays") as u32).clamp(1, 8)))),
        )
    }
}
