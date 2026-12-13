//! The reference of the view's colours seen through the world's media towards the sky (node type
//! `medium`, subtype `medium` `sky_scattered`), written another way than the technique: per
//! pixel the colour c given, the camera's ray reaching what the query meets ([`medium::length`],
//! 128 on a miss); each medium in the list's order taking the colour the one before gave: the
//! span from a to b of the ray its box holds (clipped in f64, [`medium::span_exact`]), per
//! channel the part kept exp(-tau) in f64, tau the extinction's integral over the span, halving
//! with height (`sky::seen_through::depth_exact`) and the colour sky q + (c - sky q)
//! kept, q the medium's scattering share in the channel, rounded to f32 once per medium.
//! Without the feature `media` the colour as it is. A medium holding what it does not render
//! (emission, an uneven phase, refraction) it refuses
//! ([`medium::renders`]), rather than ignore it.
mod known;

use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field,
    ray_query::{Plain, RayQuery, Set},
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky::{self, Lights},
};
use crate::image::Rgb;
use crate::nodes::medium;
use mr_core::{Component, DynNode, Io, Ray};

/// The colour `c` seen along `ray`, reaching `length`, through the medium `m` towards `sky`.
fn through(c: Rgb, ray: &Ray, length: f64, m: &Medium, sky: [f32; 3]) -> Rgb {
    let Some((a, b)) = medium::span_exact(m, ray, length) else { return c };
    Rgb([0, 1, 2].map(|k| {
        let tau = sky::seen_through::depth_exact(
            f64::from(m.extinction[k]), f64::from(m.halving), f64::from(m.base),
            f64::from(ray.origin[1]), f64::from(ray.dir[1]), a, b,
        );
        let kept = (-tau).exp();
        let towards = f64::from(sky[k]) * f64::from(m.scattering[k]);
        (towards + (f64::from(c[k]) - towards) * kept) as f32
    }))
}

/// The colour `c` seen along `ray` through every medium of `ms` in turn, towards `sky`.
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, ms: &[Medium], sky: [f32; 3], query: &Q) -> Rgb {
    if let Some(m) = ms.iter().find(|m| !medium::renders(m)) {
        panic!("refused: a medium this reference does not render (emission, anisotropy or refraction): {m:?}");
    }
    let length = f64::from(medium::length(query, ray));
    ms.iter().fold(c, |c, m| through(c, ray, length, m, sky))
}

/// The node, made with the features `F`.
pub struct Node<F>(PhantomData<F>);

/// `fogged` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media towards the sky where the node is made with them, else as it
/// is.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn fogged<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, F: Set>(
    _: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb, l: &Lights, cam: &C, query: &Q, _: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(*c, &cam.ray(px, extent), ms, l.sky, query))
}
crate::featured::featured!(fogged<C: Camera, Q: RayQuery<Plain>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    l: &Lights, cam: &C, query: &Q) -> Rgb; [media: medium::Mediated => ref ms: &media::Value]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        medium::run::<F>(io, |c, ray, i| seen(c, ray, i.media, i.sky, i.query));
    }
}

/// Makes its node with the features it is given.
struct Make;

impl mr_core::PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports(crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![medium::function_towards_sky("fogged", vec!["scalar"])],
        code: vec![("scalar", crate::featured::featured_code!("fogged"; [media]))],
        meta: &[("is", "reference"), ("medium", "sky_scattered")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, in f64: the colour given seen through the world's media towards the sky, each over the span of the camera's ray its box holds: per channel the sky times the scattering share plus the colour's difference from it times exp(-optical depth); up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make)),
        )
    })
}
