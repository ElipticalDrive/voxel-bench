//! The reference of shading with the world's lights across their extent (subtype `light`
//! `soft`), checking rounding only: as `sky::sun::shade` states it, a light seen from the hit
//! point being the share of `rays` shadow rays meeting nothing before it (`lights::reach`): ray
//! i towards d + x u + y v, d the light's direction and (u, v) its `lights::extent`, (x, y) the
//! pixel's place i on the light's shape (`lights::Shape::place` over 2048), the direction
//! computed in f64, rounded to f32 only as the ray is cast; the share k / rays in f64, rounded
//! to f32. A light of no extent, or made without the feature `extent` (its lights read
//! `lights::across`): one ray along d. It takes the technique's own places, so its
//! score shows f32 rounding alone, nothing of the sampling error: that the places sample the
//! shape rightly is shown against [`seen_fraction`], the seen fraction of the shape itself (its
//! unit tests).
mod known;

use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, RayQuery, Set},
    the_world::lighting::lights::{self, Extended, Light},
};
use mr_core::{Component, DynNode, Io, Ray};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};

/// The most rays per hit.
const MOST: u32 = 16;
/// Direction `(x, y)` (on the unit disc or square) across `light` seen from `origin`, in f64:
/// d + x u + y v, d its direction and (u, v) its extent (`lights::toward`, `lights::extent`).
fn towards(light: &Light, origin: [f32; 3], x: f64, y: f64) -> [f32; 3] {
    let d = lights::toward(light, origin).map(f64::from);
    let (u, v) = lights::extent(light, origin);
    [0, 1, 2].map(|k| (d[k] + (x * f64::from(u[k]) + y * f64::from(v[k]))) as f32)
}

/// Whether `light` has no extent seen from `origin` (one ray along its direction shows it).
fn narrow(light: &Light, origin: [f32; 3]) -> bool {
    let (u, v) = lights::extent(light, origin);
    u.iter().chain(&v).all(|&c| c == 0.0)
}

/// The fraction of `light`'s shape (directions d + x u + y v of [`towards`], (x, y) on its
/// `lights::shape`) seen from `origin`, its rays meeting nothing of `query` up to its
/// `lights::reach`, independent of any technique's places: one ray in f64 at the middle of each
/// of the shape's equal-area cells (`lights::Shape::cells`), so the answer is off the true
/// fraction only by the cells the shadow's outline crosses, within `lights::Shape::bound` per
/// straight edge of the outline crossing the shape (the disc 130 / 4096, the square 127 / 4096).
/// No extent: one ray along d.
#[cfg(test)]
pub(crate) fn seen_fraction<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light) -> f64 {
    if narrow(light, origin) {
        return f64::from(sunlit_shading::shadow(query, origin, light, lights::toward(light, origin)));
    }
    let reach = lights::reach(light, origin);
    let cells = lights::shape(light).cells();
    let free = cells.iter().filter(|&&[x, y]| query.cast(&Ray { origin, dir: towards(light, origin, x, y) }, reach).is_none()).count();
    free as f64 / cells.len() as f64
}

/// The share of `rays` rays from `origin` towards `light`'s shape meeting nothing
/// of `query`, ray i at `place(i)` (on the shape in units of 1 / `sky::sun::HALF`), its
/// direction in f64 ([`towards`]), the share in f64; no extent, or not `across`: one ray along d.
fn sampled<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, rays: u32, across: bool, place: impl Fn(u32) -> [i32; 2]) -> f64 {
    let one = !across || narrow(light, origin);
    let rays = if one { 1 } else { rays };
    let reach = lights::reach(light, origin);
    let free = (0..rays)
        .filter(|&i| {
            let dir = if one {
                lights::toward(light, origin)
            } else {
                let [a, b] = place(i);
                towards(light, origin, f64::from(a) / f64::from(sun::HALF), f64::from(b) / f64::from(sun::HALF))
            };
            query.cast(&Ray { origin, dir }, reach).is_none()
        })
        .count();
    free as f64 / f64::from(rays)
}

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F: Set>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], node: &Node<F>, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
    sun::shade(c, n, h.t, ray, l, ls, |origin, li, _| sampled(query, origin, li, node.rays, mr_core::holds::<F, Extended>(), |i| lights::shape(li).place(px, i)) as f32)
}

/// The node: the parts its hits hold and its rays per hit and light.
pub struct Node<F> {
    held: u32,
    rays: u32,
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
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    Rgb(shade(h, &cam.ray(px, extent), px, node, list, l, ls, query, pics.map(|p| &**p)).0)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>, extent: Extended]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let node = &*self;
        sunlit_shading::run::<S, F>(io, |px, h, ray, i: &Inputs| shade(h, ray, px, node, i.list, &i.sky, i.lights, i.query, i.pics));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<()>);

impl mr_core::PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        let Node { held, rays, .. } = self.0;
        Box::new(Node::<F> { held, rays, features: PhantomData })
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_reading(sunlit_shading::hits(), sky::lit::port("sky"), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SOFT_SHADOWS.to_vec(),
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures, extent]))],
        meta: &[("is", "reference"), ("light", "soft")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: rounding only (the technique's own places); the material's colour times the side's light, plus per light times its strength, n . toward and the share of shadow rays towards places across its extent meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                mr_core::pick_with::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), rays: (k.get("rays") as u32).clamp(1, MOST), features: PhantomData }))
            }),
        )
    })
}

#[cfg(test)]
mod tests;
