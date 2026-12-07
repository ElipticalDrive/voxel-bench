//! The reference of shading with sunlight seen through a uniform medium lit by the sun (subtype
//! `light` `medium`), its own march in f64: the surface's colour c as `lights::sun::shade`
//! states it with one shadow ray (the sky on a miss); L the hit's t, or 128 on a miss; the pixel
//! c exp(-density L) plus the sun's strength times the sum, over the parts i of `steps` equal
//! parts of the ray whose middle sees the sun, of exp(-density L i / steps) - exp(-density L
//! (i + 1) / steps), every term in f64, rounded to f32 once at the end. A part's middle, the
//! ray at L (i + 1/2) / steps, is computed in f64 and rounded to f32 as its shadow ray is cast
//! (one ray towards the sun meeting nothing up to t = 1000). It takes the technique's own parts,
//! so its score shows rounding (and a shadow ray's start rounded otherwise flipping where it
//! grazes an edge), nothing of the march's sampling: that the in-scattered light sums to the
//! closed form 1 - exp(-density L) where the whole ray sees the sun is its unit test's.
mod known;
#[cfg(test)]
mod tests;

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

/// How far the medium reaches along a ray meeting nothing.
const FAR: f64 = 128.0;
/// The most parts of a ray.
const MOST: u32 = 32;

/// The share of the light scattered into `ray` of length `length` through a medium of
/// `density`, by the parts of `steps` whose middle sees the sun along `toward`, in f64.
#[allow(clippy::too_many_arguments)]
fn scattered<I: Set, Q: RayQuery<I> + ?Sized>(ray: &Ray, length: f64, density: f64, steps: u32, toward: [f32; 3], query: &Q) -> f64 {
    let n = f64::from(steps);
    let left = |s: f64| (-density * length * s / n).exp();
    (0..steps)
        .filter(|&i| {
            let m = length * (f64::from(i) + 0.5) / n;
            let origin = [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * m) as f32);
            query.cast(&Ray { origin, dir: toward }, sun::TMAX).is_none()
        })
        .map(|i| left(f64::from(i)) - left(f64::from(i + 1)))
        .sum()
}

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read), seen through the medium of `node`.
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F>(
    h: &Hit<S>, ray: &Ray, node: &Node<F>, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q, pics: Option<&Pictures>,
) -> Rgb {
    let (c, length) = if h.material == 0 {
        (l.sky, FAR)
    } else {
        let n = h.part::<Orientation>();
        let seen = |origin| if query.cast(&Ray { origin, dir: sun.toward }, sun::TMAX).is_none() { 1.0 } else { 0.0 };
        (sun::shade(pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>())), n, h.t, ray, l, sun.toward, sun.strength, seen), f64::from(h.t))
    };
    let density = f64::from(node.density);
    if density == 0.0 {
        return c;
    }
    let kept = (-density * length).exp();
    let s = scattered(ray, length, density, node.steps, sun.toward, query);
    [0, 1, 2].map(|k| (f64::from(c[k]) * kept + f64::from(sun.strength[k]) * s) as f32)
}

/// The node: the parts its hits hold, the medium's density and the parts of a ray.
pub struct Node<F> {
    held: u32,
    density: f32,
    steps: u32,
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
    shade(h, &cam.ray(px, extent), node, list, l, sun, query, pics.map(|p| &**p))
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
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), node, list, &l, &sun, &*query, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// The knobs: the medium's density and the parts of a ray.
fn knobs() -> Vec<KnobDecl> {
    vec![
        KnobDecl { name: "density", default: 0.02, doc: "how thick the medium is, per unit of distance along the ray (0: none, the surface as one shadow ray shows it)", ..Default::default() },
        KnobDecl { name: "steps", default: 8.0, doc: "how many equal parts of the ray send a shadow ray towards the sun, 1 to 32 (whole)", ..Default::default() },
    ]
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<()>);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        let Node { held, density, steps, .. } = self.0;
        Box::new(Node::<F> { held, density, steps, features: PhantomData })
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
            lights::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
            pictures::port("pictures"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: knobs(),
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
        code: vec![
                        ("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures])),
        ],
        meta: &[("is", "reference"), ("light", "medium")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, its own march in f64: the surface as one shadow ray shows it, seen through a uniform medium: times exp(-density t), plus the sun's strength times the shares of 1 - exp(-density t) of the ray's parts whose middle sees the sun; sky on a miss, through the medium up to a far distance.",
            mr_core::node_maker(|k| {
                let density = (k.get("density") as f32).max(0.0);
                mr_core::pick_with::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), density, steps: (k.get("steps") as u32).clamp(1, MOST), features: PhantomData }))
            }),
        )
    }
}
