//! Shading with sunlight and one shadow ray per hit: a miss shows the sky; a hit's colour is the
//! material's colour times the light on the face's side, plus the material's colour times the
//! sun's strength times n . toward where that is above 0 and a ray from the hit point towards
//! the sun meets nothing up to t = 1000. The hit point: the camera's ray for the pixel at the
//! hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query read as
//! one of plain hits) and built together by its element function (per holding of its hits and
//! of its query); WGSL calling the query as primary rays do.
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
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Ray, Read, Write};
use crate::image::Rgb;

/// How far the hit point is moved off the face, along its orientation.
const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
const TMAX: f32 = 1000.0;

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read).
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let c = materials::colour(list, h.material);
    let n = h.part::<Orientation>();
    let side = l.side(n);
    let d = sun.toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let mut direct = 0.0;
    if facing > 0.0 {
        let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
        if query.cast(&Ray { origin, dir: d }, TMAX).is_none() {
            direct = facing;
        }
    }
    [0, 1, 2].map(|k| c[k] * side + c[k] * sun.strength[k] * direct)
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
    var direct = 0.0;
    if (facing > 0.0) {
        let r = $camera.ray(px, screen);
        let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
        let q = $query.cast(Ray(origin, d), 1000.0);
        if (q.material == 0u) { direct = facing; }
    }
    return Rgb(m.r * side + m.r * s.r * direct, m.g * side + m.g * s.g * direct, m.b * side + m.b * s.b * direct);
}
";

/// The node; its field: the parts its hits hold.
pub struct Node(u32);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, sun, query)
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
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, &sun, &*query));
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
        meta: &[("is", "technique"), ("light", "shadowed")],
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_in(k, 0)))),
        )
    }
}
