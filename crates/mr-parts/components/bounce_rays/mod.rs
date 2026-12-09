//! Shading with sunlight, one shadow ray and one diffuse bounce per hit (subtype `light`
//! `bounced`): a miss shows the sky; a hit's colour is the material's colour times the light on
//! the face's side, plus the material's colour times the sun's strength times n . toward where
//! that is above 0 and a ray from the hit point towards the sun meets nothing up to t = 1000,
//! plus the material's colour times the shaded colour of what a bounce ray meets: the sky on a
//! miss, else the same ambient and direct terms of the hit it meets. The bounce ray leaves the
//! hit point along a direction drawn per pixel and frame from `seed` (each component in [-1, 1),
//! turned to the face's side), reaching t = 8 in units of it. The face of the hit it meets: the
//! axis along which that hit's point lies nearest a bound of its cell (the first of equally
//! near ones), pointing out of the cell. The hit point: the ray at the hit's `t`, plus the
//! orientation times 1/1024. Scalar, by its node object (its query read as one of plain hits)
//! and built together by its element function (per holding of its hits and of its query).
//! With the feature `textures` (pictures fed on the port `pictures`): a material's colour is
//! the texel at the place on the side hit where it has a picture there, for the bounce ray's
//! hit too (its place: where the bounce ray meets the face given it, `ray_query::place`).
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;
use crate::random::hash;

/// How far a bounce ray goes, in units of its direction.
const BOUNCE: f32 = 8.0;

/// The bounce direction of pixel `px` in frame `frame`, before it is turned: each component a
/// multiple of 2^-23 in [-1, 1).
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    [0, 1, 2].map(|_| {
        s = hash(s);
        (s >> 8) as f32 / 8_388_608.0 - 1.0
    })
}

/// The orientation of a hit at `p` in `cell`: along the axis where `p` is nearest a bound of
/// the cell, pointing out of it.
fn face(p: [f32; 3], cell: [i32; 3]) -> [f32; 3] {
    let near = |a: usize| {
        let (low, high) = (p[a] - cell[a] as f32, cell[a] as f32 + 1.0 - p[a]);
        (low.abs().min(high.abs()), if high.abs() < low.abs() { 1.0 } else { -1.0 })
    };
    let mut axis = 0;
    for a in 1..3 {
        if near(a).0 < near(axis).0 {
            axis = a;
        }
    }
    let mut n = [0.0; 3];
    n[axis] = near(axis).1;
    n
}

/// The ambient and direct terms of a hit of material `material` at `at` (before the offset)
/// oriented `n`, its point moved off the face, and that point.
fn lit<I: Set, Q: RayQuery<I> + ?Sized>(c: [f32; 3], at: [f32; 3], n: [f32; 3], l: &Lights, ls: &[Light], query: &Q) -> (Rgb, [f32; 3]) {
    let origin = sun::point(at, n);
    let d = sun.toward;
    let seen = || if query.cast(&Ray { origin, dir: d }, sun::TMAX).is_none() { 1.0 } else { 0.0 };
    (sun::lit(c, n, l, 1.0, d, sun.strength, seen), origin)
}

/// The colour of hit `h`, met along `ray` at pixel `px`, its bounce drawn for `seed` and
/// `frame`, of a query of hits holding `I` (none of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, px: [u32; 2], seed: u32, frame: u32, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
    let (own, origin) = lit(c, sun::at(ray, h.t), n, l, ls, query);
    let e = drawn(seed, px, frame);
    let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
    let bounced = match query.cast(&Ray { origin, dir }, BOUNCE) {
        None => l.sky,
        Some(b) => {
            let p = [0, 1, 2].map(|k| origin[k] + dir[k] * b.t);
            let m = face(p, b.cell);
            let at = || (ray_query::side(m), ray_query::place(&Ray { origin, dir }, b.t, b.cell, m));
            *lit(pictures::surface(list, pics, b.material, at), p, m, l, ls, query).0
        }
    };
    Rgb([0, 1, 2].map(|k| own[k] + c[k] * bounced[k]))
}

/// The node: the parts its hits hold, its seed and the frame's number (how many frames
/// `advance` began).
pub struct Node<F> {
    held: u32,
    seed: u32,
    frame: u32,
    features: PhantomData<F>,
}

/// A new frame begins: its bounces drawn anew.
#[inline]
pub fn advance<F>(node: &mut Node<F>) {
    node.frame = node.frame.wrapping_add(1);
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
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), px, node.seed, node.frame, list, l, ls, query, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            advance(self);
        } else {
            let held = self.held;
            ray_query::run(self, held, io)
        }
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let ls: &lights::Value = io.input(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let pics = mr_core::holds::<F, Textured>().then(|| io.input::<pictures::Value>(7));
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let (seed, frame) = (self.seed, self.frame);
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), px, seed, frame, list, &l, ls, &*query, pics.map(|p| &**p)));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<()>);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        let Node { held, seed, frame, .. } = self.0;
        Box::new(Node::<F> { held, seed, frame, features: PhantomData })
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads(ray_query::ORIENTATION)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            crate::edges::the_world::port("materials").reads("materials.colours"),
            crate::edges::the_world::port("sky").reads("lighting.sky"),
            crate::edges::the_world::port("lights").reads("lighting.lights").code("wgsl", lights::WGSL),
            camera::port("camera"),
            ray_query::port("query"),
            crate::edges::the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::BOUNCES.to_vec(),
        functions: vec![
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("advance", Domain::Once)
            },
            FnDecl {
                reads: vec![
                    Read::State,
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
            },
        ],
        code: vec![("scalar", ray_query::holdings_code!("colour", ["advance"], "hits", "query"; [textures]))],
        meta: &[("is", "technique"), ("light", "bounced")],
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing, plus times the shaded colour of what a bounce ray drawn per pixel and frame meets; sky on a miss.",
            mr_core::node_maker(|k| {
                let node = Node { held: ray_query::held_in(k, 0), seed: k.get("seed") as u32, frame: 0, features: PhantomData };
                mr_core::pick_with::<holds::Features, _>(k, Make(node))
            }),
        )
    })
}
