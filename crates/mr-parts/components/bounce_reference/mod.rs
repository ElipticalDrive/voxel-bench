//! The reference of shading with sunlight, a shadow ray and one diffuse bounce (subtype `light`
//! `bounced`), per pixel as plainly as it is stated: a miss shows the sky; a hit's colour is its
//! lit colour plus the material's colour times the colour the bounce brings. A hit's lit colour
//! (of material colour c, at point a, oriented n; no orientation: as facing up, no direct
//! light): c times the light on the face's side, plus c times the sun's strength times n .
//! toward where that is above 0 and a ray from p = a + n/1024 (each component in that order)
//! towards the sun meets nothing up to t = 1000. The bounce: from p of the hit, along the
//! direction drawn for the pixel and frame (see [`drawn`]: from `seed`, the pixel and the frame's
//! number, how many frames began) and negated where it points behind the face (n . d < 0), a
//! ray reaching t = 8; on a miss it brings the sky, else the lit colour of the hit it meets at
//! p + d t, oriented along the axis where that point lies nearest a bound of the hit's cell
//! (the first of equally near ones), pointing out of the cell (a bound at distance as near
//! below as above: the lower). The hit point a: the camera's ray for the pixel at the hit's t.
//! Each step an f32 one; each colour component (c * side + (c * strength) * direct) + c * brought.
//! With the feature `textures` (pictures fed on the port `pictures`): a material's colour is
//! the texel at the place on the side hit where it has a picture there, for the bounce ray's
//! hit too (its place: where the bounce ray meets the face given it, `ray_query::place`).
mod known;

use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::Lights,
    the_world::materials::{self, pictures::{self, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;
use crate::random::hash;

/// The direction drawn for pixel `px` in frame `frame`: s = hash(seed ^ hash(x ^ hash(y ^
/// hash(frame)))), then per component s = hash(s) and the component (s >> 8) / 2^23 - 1.
pub fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    let mut d = [0.0; 3];
    for c in &mut d {
        s = hash(s);
        *c = (s >> 8) as f32 / 8_388_608.0 - 1.0;
    }
    d
}

/// The lit colour of material `m` at `a` oriented `n`, and the point moved off the face.
fn lit<I: Set, Q: RayQuery<I> + ?Sized>(c: [f32; 3], a: [f32; 3], n: [f32; 3], l: &Lights, ls: &[Light], query: &Q) -> (Rgb, [f32; 3]) {
    let p = [a[0] + n[0] / 1024.0, a[1] + n[1] / 1024.0, a[2] + n[2] / 1024.0];
    let t = sun.toward;
    let facing = n[0] * t[0] + n[1] * t[1] + n[2] * t[2];
    let direct = if facing > 0.0 && query.cast(&Ray { origin: p, dir: t }, 1000.0).is_none() { facing } else { 0.0 };
    let side = l.side(n);
    (Rgb([0, 1, 2].map(|k| c[k] * side + c[k] * sun.strength[k] * direct)), p)
}

/// The orientation of a hit at `p` in `cell`.
fn oriented(p: [f32; 3], cell: [i32; 3]) -> [f32; 3] {
    let mut best: Option<(f32, usize, f32)> = None;
    for a in 0..3 {
        let below = (p[a] - cell[a] as f32).abs();
        let above = (cell[a] as f32 + 1.0 - p[a]).abs();
        let (far, sign) = if above < below { (above, 1.0) } else { (below, -1.0) };
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, a, sign));
        }
    }
    let (_, a, sign) = best.expect("three axes");
    let mut n = [0.0; 3];
    n[a] = sign;
    n
}

/// The node: the parts its hits hold, its seed and the frame's number.
pub struct Node<F> {
    held: u32,
    seed: u32,
    frame: u32,
    features: PhantomData<F>,
}

/// A new frame begins.
#[inline]
pub fn advance<F>(node: &mut Node<F>) {
    node.frame = node.frame.wrapping_add(1);
}

/// The colour of pixel `px`, its hit `h`, for scalar code built together (one function per
/// holding of its hits and of the query it calls: [`holds`]) and the node object alike.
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
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let ray = cam.ray(px, extent);
    let n = h.part::<Orientation>();
    let a = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t);
    let pics = pics.map(|p| &**p);
    let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
    let (own, p) = lit(c, a, n, l, ls, query);
    let mut d = drawn(node.seed, px, node.frame);
    if n[0] * d[0] + n[1] * d[1] + n[2] * d[2] < 0.0 {
        d = d.map(|v| -v);
    }
    let brought = match query.cast(&Ray { origin: p, dir: d }, 8.0) {
        None => l.sky,
        Some(b) => {
            let q = [0, 1, 2].map(|k| p[k] + d[k] * b.t);
            let m = oriented(q, b.cell);
            let at = || (ray_query::side(m), ray_query::place(&Ray { origin: p, dir: d }, b.t, b.cell, m));
            *lit(pictures::surface(list, pics, b.material, at), q, m, l, ls, query).0
        }
    };
    Rgb([0, 1, 2].map(|k| own[k] + c[k] * brought[k]))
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
        let mut values = vec![];
        for y in rows[0]..rows[1] {
            for x in 0..extent[0] {
                let h = &row[(y - rows[0]) as usize * extent[0] as usize + x as usize];
                values.push(colour(self, [x, y], extent, h, list, &l, ls, &**cam, &*query, F::NONE, pics));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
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
            FnDecl { reads: vec![Read::State], writes: vec![Write::State], pure: true, apis: vec!["scalar"], ..FnDecl::new("advance", Domain::Once) },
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
        meta: &[("is", "reference"), ("light", "bounced")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the lit colour of the hit (the material times the side's light, plus times the sun's strength and n . toward where the way to the sun is free) plus the material times what a bounce ray drawn per pixel and frame brings; sky on a miss.",
            mr_core::node_maker(|k| {
                let node = Node { held: ray_query::held_in(k, 0), seed: k.get("seed") as u32, frame: 0, features: PhantomData };
                mr_core::pick_with::<holds::Features, _>(k, Make(node))
            }),
        )
    })
}
