//! The reference of shading with sunlight from the sun's disc (subtype `light` `soft`), checking
//! rounding only: as `lights::sun::shade` states it, the sun seen from the hit point being the
//! share of `rays` shadow rays meeting nothing up to t = 1000: ray i towards d + radius (x u + y v),
//! d the sun's direction, (x, y) the pixel's place i on the unit disc (`lights::sun::place` over
//! 2048), the vectors (u, v) across d by Duff et al. and the direction computed in f64, rounded to
//! f32 only as the ray is cast; the share k / rays in f64, rounded to f32. Radius 0: one ray along
//! d. It takes the technique's own places, so its score shows f32 rounding alone, nothing of the
//! sampling error: that the places sample the disc rightly is shown against [`seen_fraction`],
//! the seen fraction of the disc itself (its unit tests).
mod known;

use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, sun, Lights},
    materials::{self, pictures::{self, Pictures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, PickParts, Ray, Read, Write};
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

/// Rings of the quadrature of [`seen_fraction`].
pub const RINGS: u32 = 32;
/// Spokes of the quadrature of [`seen_fraction`].
pub const SPOKES: u32 = 128;

/// The fraction of the disc of `radius` about unit vector `d` (directions d + radius (x u + y v),
/// (x, y) on the unit disc) seen from `origin`, its rays meeting nothing of `query` up to t =
/// 1000, independent of any technique's places: an equal-area quadrature of the disc in f64, one
/// ray at the middle of each of [`RINGS`] x [`SPOKES`] cells (ring j between radii sqrt(j / R)
/// and sqrt((j + 1) / R), spoke k between angles 2 pi k / S and 2 pi (k + 1) / S; the ray at
/// radius sqrt((j + 1/2) / R), angle 2 pi (k + 1/2) / S). Each cell is 1 / (R S) of the disc, so
/// the answer is off the true fraction only by the cells the shadow's outline crosses: a
/// straight outline meets each ring's circles at most twice and at most half the spokes plus
/// one, at most 2 R + S / 2 + 2 cells, within (2 R + S / 2 + 2) / (R S) = 130 / 4096 (0.032) of
/// the true fraction per straight edge of the outline crossing the disc. Radius 0: one ray along
/// d.
pub fn seen_fraction<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], d: [f32; 3], radius: f32) -> f64 {
    if radius == 0.0 {
        return if query.cast(&Ray { origin, dir: d }, sun::TMAX).is_none() { 1.0 } else { 0.0 };
    }
    let mut free = 0u32;
    for j in 0..RINGS {
        let r = ((f64::from(j) + 0.5) / f64::from(RINGS)).sqrt();
        for k in 0..SPOKES {
            let a = std::f64::consts::TAU * (f64::from(k) + 0.5) / f64::from(SPOKES);
            let dir = towards(d, radius, r * a.cos(), r * a.sin());
            free += u32::from(query.cast(&Ray { origin, dir }, sun::TMAX).is_none());
        }
    }
    f64::from(free) / f64::from(RINGS * SPOKES)
}

/// The share of `rays` rays from `origin` towards the disc of `radius` about `d` meeting nothing
/// of `query`, ray i at `place(i)` (on the unit disc in units of 1 / `lights::sun::HALF`), its
/// direction in f64 ([`towards`]), the share in f64; radius 0: one ray along d.
fn sampled<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], d: [f32; 3], radius: f32, rays: u32, place: impl Fn(u32) -> [i32; 2]) -> f64 {
    let rays = if radius == 0.0 { 1 } else { rays };
    let free = (0..rays)
        .filter(|&i| {
            let dir = if radius == 0.0 {
                d
            } else {
                let [a, b] = place(i);
                towards(d, radius, f64::from(a) / f64::from(sun::HALF), f64::from(b) / f64::from(sun::HALF))
            };
            query.cast(&Ray { origin, dir }, sun::TMAX).is_none()
        })
        .count();
    free as f64 / f64::from(rays)
}

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], node: &Node<F>, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q, pics: Option<&Pictures>,
) -> Rgb {
    let d = sun.toward;
    if h.material == 0 {
        return l.sky;
    }
    let n = h.part::<Orientation>();
    sun::shade(pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>())), n, h.t, ray, l, sun.toward, sun.strength, |origin| {
        sampled(query, origin, d, node.radius, node.rays, |i| sun::place(px, i)) as f32
    })
}

/// The node: the parts its hits hold, its rays per hit and the disc's radius.
pub struct Node<F> {
    held: u32,
    rays: u32,
    radius: f32,
    features: PhantomData<F>,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    node: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), px, node, list, l, sun, query, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let sun: Sunlight = *io.input::<Sunlight>(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(7));
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let node = &*self;
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), px, node, list, &l, &sun, &*query, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<()>);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        let Node { held, rays, radius, .. } = self.0;
        Box::new(Node::<F> { held, rays, radius, features: PhantomData })
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads(ray_query::ORIENTATION)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            materials::port("materials"),
            lights::lit::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
            pictures::port("pictures"),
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
                Read::Input { input: 7, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures]))],
        meta: &[("is", "reference"), ("light", "soft")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: rounding only (the technique's own places); the material's colour times the side's light, plus times the sun's strength, n . toward and the share of shadow rays towards places on the sun's disc meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                let radius = (k.get("radius") as f32).clamp(0.0, WIDEST);
                mr_core::pick_with::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), rays: (k.get("rays") as u32).clamp(1, MOST), radius, features: PhantomData }))
            }),
        )
    }
}

#[cfg(test)]
mod tests;
