//! The reference of shading with sunlight from the sun's disc (subtype `light` `soft`): as
//! `lights::sun::shade` states it, the sun seen from the hit point being the share of `rays`
//! shadow rays meeting nothing up to t = 1000: ray i towards d + radius (x u + y v), d the sun's
//! direction, (x, y) the pixel's place i on the unit disc (`lights::sun::place` over 2048), the
//! vectors (u, v) across d by Duff et al. and the direction computed in f64, rounded to f32 only
//! as the ray is cast; the share k / rays in f64, rounded to f32. Radius 0: one ray along d.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, sun, Lights},
    materials,
    ray_query::{self, Hit, Orientation, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};
use crate::image::Rgb;

/// The most rays per hit.
const MOST: u32 = 16;
/// The largest radius.
const WIDEST: f32 = 1.0;

/// Direction `(x, y)` (on the unit disc) of the disc of `radius` about unit vector `d`, in f64:
/// u = (1 + s x^2 a, s b, -s x), v = (b, s + y^2 a, -y) with s the sign of d's z (1 at 0),
/// a = -1 / (s + z), b = x y a.
fn towards(d: [f32; 3], radius: f32, x: f64, y: f64) -> [f32; 3] {
    let [dx, dy, dz] = d.map(f64::from);
    let s = if dz >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (s + dz);
    let b = dx * dy * a;
    let (u, v) = ([1.0 + s * dx * dx * a, s * b, -s * dx], [b, s + dy * dy * a, -dy]);
    let r = f64::from(radius);
    [0, 1, 2].map(|k| ([dx, dy, dz][k] + r * (x * u[k] + y * v[k])) as f32)
}

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, px: [u32; 2], node: &Node, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q) -> Rgb {
    let d = sun.toward;
    if h.material == 0 {
        return l.sky;
    }
    let n = h.part::<Orientation>();
    sun::shade(materials::colour(list, h.material), n, h.t, ray, l, sun.toward, sun.strength, |origin| {
        let rays = if node.radius == 0.0 { 1 } else { node.rays };
        let free = (0..rays)
            .filter(|&i| {
                let dir = if node.radius == 0.0 {
                    d
                } else {
                    let [a, b] = sun::place(px, i);
                    towards(d, node.radius, f64::from(a) / f64::from(sun::HALF), f64::from(b) / f64::from(sun::HALF))
                };
                query.cast(&Ray { origin, dir }, sun::TMAX).is_none()
            })
            .count();
        (free as f64 / f64::from(rays)) as f32
    })
}

/// The node: the parts its hits hold, its rays per hit and the disc's radius.
pub struct Node {
    held: u32,
    rays: u32,
    radius: f32,
}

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
    shade(h, &cam.ray(px, extent), px, node, list, l, sun, query)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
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
        let node = &*self;
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), px, node, list, &l, &sun, &*query));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION),
            camera_data::port("view"),
            materials::port("materials"),
            lights::lit::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![
            KnobDecl { name: "radius", default: 0.0625, doc: "the sun disc's radius at distance 1 across its direction, 0 to 1 (its angular radius atan of it); 0 one ray, the hard shadow", ..Default::default() },
            KnobDecl { name: "rays", default: 8.0, doc: "how many shadow rays per hit towards places on the disc, 1 to 16 (whole)", ..Default::default() },
        ],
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
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"))],
        meta: &[("is", "reference"), ("light", "soft")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the side's light, plus times the sun's strength, n . toward and the share of shadow rays towards places on the sun's disc meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                let radius = (k.get("radius") as f32).clamp(0.0, WIDEST);
                Box::new(Node { held: ray_query::held_in(k, 0), rays: (k.get("rays") as u32).clamp(1, MOST), radius })
            }),
        )
    }
}

