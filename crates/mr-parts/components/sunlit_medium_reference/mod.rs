//! The reference of the view's colours seen through the world's media lit by its lights (node
//! type `medium`, subtype `medium` `seen_through`), its own march in f64: per pixel the colour c
//! given, the camera's ray reaching what the query meets ([`medium::length`], 128 on a miss);
//! each medium in the list's order taking the colour the one before gave: over the span from a
//! to b of the ray its box holds (clipped in f64, S = b - a), per channel (density its
//! extinction there) the pixel is c exp(-density S) plus, per light, its strength (at the span's middle) times the medium's scattering share times the
//! sum, over the parts i of `steps` equal parts of the span whose middle sees the light, of
//! exp(-density S i / steps) - exp(-density S (i + 1) / steps), every term in f64, rounded to f32
//! once per medium. A part's middle, the ray at a + S (i + 1/2) / steps, is computed in f64 and
//! rounded to f32 as its shadow ray is cast (one ray towards the light meeting nothing before
//! it). It takes the technique's own parts, so its score shows rounding (and a shadow ray's
//! start rounded otherwise flipping where it grazes an edge), nothing of the march's sampling:
//! that the in-scattered light sums to the closed form 1 - exp(-density S) where the whole span
//! sees the light is its unit test's. Without the feature `media` the colour as it is.
//! A medium holding what it does not render (emission, an uneven phase, thinning with height,
//! refraction) it refuses ([`renders`]), rather than ignore it.
mod known;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use crate::edges::{
    field,
    camera::Camera,
    ray_query::{Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
};
use crate::image::Rgb;
use crate::nodes::medium;
use mr_core::{Component, DynNode, Io, Ray};

/// The most parts of a ray.
const MOST: u32 = 32;

/// The ray at `t`, in f64, rounded to f32.
fn at(ray: &Ray, t: f64) -> [f32; 3] {
    [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * t) as f32)
}

/// The span of `ray` from 0 to `length` the box of `m` holds, in f64, where it holds some.
fn span(m: &Medium, ray: &Ray, length: f64) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, length);
    for k in 0..3 {
        let d = f64::from(ray.dir[k]);
        let a = (f64::from(m.lo[k]) - f64::from(ray.origin[k])) / d;
        let b = (f64::from(m.hi[k]) - f64::from(ray.origin[k])) / d;
        from = from.max(a.min(b));
        to = to.min(a.max(b));
    }
    (from < to).then_some((from, to))
}

/// The share of the light scattered into `ray` over the span from `a` of length `s` through a
/// medium of `density`, by the parts of `steps` whose middle sees `light` by one shadow ray, in
/// f64.
fn scattered<I: Set, Q: RayQuery<I> + ?Sized>(ray: &Ray, a: f64, s: f64, density: f64, steps: u32, light: &Light, query: &Q) -> f64 {
    let n = f64::from(steps);
    let left = |i: f64| (-density * s * i / n).exp();
    (0..steps)
        .filter(|&i| {
            let origin = at(ray, a + s * (f64::from(i) + 0.5) / n);
            query.cast(&Ray { origin, dir: lights::toward(light, origin) }, lights::reach(light, origin)).is_none()
        })
        .map(|i| left(f64::from(i)) - left(f64::from(i + 1)))
        .sum()
}

/// The colour `c` seen along `ray`, reaching `length`, through the medium `m` lit by `ls`.
fn through<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, length: f64, m: &Medium, steps: u32, ls: &[Light], query: &Q) -> Rgb {
    let density = m.extinction.map(|e| f64::from(e.max(0.0)));
    let Some((a, b)) = span(m, ray, length) else { return c };
    if density == [0.0; 3] {
        return c;
    }
    let s = b - a;
    let middle = at(ray, a + s * 0.5);
    let mut out = [0, 1, 2].map(|k| f64::from(c[k]) * (-density[k] * s).exp());
    for li in ls {
        let strength = lights::strength(li, middle);
        for k in 0..3 {
            let lit = scattered(ray, a, s, density[k], steps, li, query);
            out[k] += f64::from(strength[k]) * f64::from(m.scattering[k]) * lit;
        }
    }
    Rgb(out.map(|x| x as f32))
}

/// Whether `m` holds nothing this reference does not render: no emission, an even phase, the
/// same at every height and an index of refraction of 1 (the world describes more: it refuses
/// what it would otherwise ignore).
fn renders(m: &Medium) -> bool {
    let none = Medium::everywhere(0.0);
    (m.emission, m.anisotropy, m.halving, m.ior) == (none.emission, none.anisotropy, none.halving, none.ior)
}

/// The colour `c` seen along `ray` through every medium of `ms` in turn.
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, ms: &[Medium], steps: u32, ls: &[Light], query: &Q) -> Rgb {
    if let Some(m) = ms.iter().find(|m| !renders(m)) {
        panic!("refused: a medium this reference does not render (emission, anisotropy, thinning with height or refraction): {m:?}");
    }
    let length = f64::from(medium::length(query, ray));
    ms.iter().fold(c, |c, m| through(c, ray, length, m, steps, ls, query))
}

/// The node: the parts of a ray.
pub struct Node<F> {
    steps: u32,
    features: PhantomData<F>,
}

/// `colour` per pixel, for scalar code built together: the colour given seen along the
/// camera's ray through the world's media where the node is made with them, else as it is;
/// generic over the camera and the query, either compiled in where the build gives it as its
/// provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, F: Set>(
    node: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, _: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(*c, &cam.ray(px, extent), ms, node.steps, ls, query))
}
crate::featured::featured!(colour<C: Camera, Q: RayQuery<Plain>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    ls: &lights::Value, cam: &C, query: &Q) -> Rgb; [media: medium::Mediated => ref ms: &media::Value]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let steps = self.steps;
        medium::run::<F>(io, |c, ray, i| seen(c, ray, i.media, steps, i.lights, i.query));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(u32);

impl mr_core::PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F> { steps: self.0, features: PhantomData })
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports(crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![medium::function("colour", vec!["scalar"])],
        code: vec![("scalar", crate::featured::featured_code!("colour"; [media]))],
        meta: &[("is", "reference"), ("medium", "seen_through")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, its own march in f64: the colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-density span), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-density span) of the span's parts whose middle sees the light; up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                let steps = (k.get("steps") as u32).clamp(1, MOST);
                mr_core::pick_with::<holds::Features, _>(k, Make(steps))
            }),
        )
    })
}
