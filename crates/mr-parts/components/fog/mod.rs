//! The view's colours seen through the world's media towards the sky (node type `medium`,
//! subtype `medium` `sky_scattered`, fog): per pixel the colour c given, the camera's ray
//! reaching as far as the query meets something ([`medium::length`], [`medium::FAR`] on a miss),
//! each medium in the list's order taking the colour the one before gave: over the span of the
//! ray its box holds ([`medium::span`], from a to b, S = b - a), per colour channel the optical
//! depth tau over it (`Medium::depth`, the world's description's: the extinction times S where
//! the medium is even), and the pixel becomes c seen through tau towards the sky
//! times the medium's scattering share in that channel (`sky::seen_through::seen`: below tau
//! 1/2 c + (sky - c) (1 - exp(-tau)), from 1/2 on sky + (c - sky) exp(-tau), the factor the
//! smaller of the share and the part kept, so a colour or a sky of 0 leaves the other's product
//! within a few steps). Of the medium it reads only the box, the extinction, the halving, the
//! base and the scattering share; every shape the description composes alike, none a
//! component of its own. An extinction of 0 (or a box the ray misses) gives the colour back bit
//! for bit. Each step an f32 one (the depth's exponents double-f32), alike in scalar code and
//! WGSL but for exp, which WGSL need not round correctly; against the reference (f64, rounded
//! once) within a few steps. Without the feature `media` the colour as it is.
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
fn through(c: Rgb, ray: &Ray, length: f32, m: &Medium, sky: [f32; 3]) -> Rgb {
    let Some((a, b)) = medium::span(m, ray, length) else { return c };
    let tau = m.depth(ray, a, b - a);
    Rgb(sky::seen_through::seen(tau, *c, [0, 1, 2].map(|k| sky[k] * m.scattering[k])))
}

/// The colour `c` seen along `ray` through every medium of `ms` in turn, towards `sky`.
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, ms: &[Medium], sky: [f32; 3], query: &Q) -> Rgb {
    let length = medium::length(query, ray);
    ms.iter().fold(c, |c, m| through(c, ray, length, m, sky))
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!(
    media::depth_wgsl!(),
    "
fn $self.fogged(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    var o = vec3<f32>(c.x, c.y, c.z);
$with media
    let l = $any.sky(0u);
    let sky = vec3<f32>(l.r, l.g, l.b);
    let r = $camera.ray(px, screen);
    let h = $query.cast(r, 1000.0);
    var length = 128.0;
    if (h.material != 0u) { length = h.t; }
    for (var m = 0u; m < $count.media; m++) {
        let me = $any.media(m);
        let lo = (vec3<f32>(me.lx, me.ly, me.lz) - r.origin) / r.dir;
        let hi = (vec3<f32>(me.hx, me.hy, me.hz) - r.origin) / r.dir;
        var a = 0.0;
        var b = length;
        for (var k = 0u; k < 3u; k++) {
            a = max(a, min(lo[k], hi[k]));
            b = min(b, max(lo[k], hi[k]));
        }
        if (!(a < b)) { continue; }
        let tau = $self.media_depth(me, r, a, b - a);
        o = lights_seen(o, sky * vec3<f32>(me.scattering_r, me.scattering_g, me.scattering_b), tau);
    }
$end
    return Rgb(o.x, o.y, o.z);
}
"
);

/// The node, made with the features `F`.
pub struct Node<F>(PhantomData<F>);

/// `fogged` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media towards the sky where the node is made with them, else as it
/// is; generic over the camera and the query, either compiled in where the build gives it as
/// its provider's own value.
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
        inputs: medium::ports(sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![medium::function_towards_sky("fogged", vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("fogged"; [media]))],
        meta: &[("is", "technique"), ("medium", "sky_scattered")],
        // Rounding: the depth within 5 steps of its integral (media::tests::depth_within_steps),
        // the part kept exp(-tau) moving by tau times that, so by the depth: 2 steps seen where
        // it stays below 3 (one_medium), 49 where a medium thickening downwards reaches some
        // tens (varied_media); on a GPU its exp, not correctly rounded, off by more as its argument
        // grows: 10 and 173 seen on NVIDIA.
        loss: mr_core::Loss::Rounding(&[("cpu", 49), ("gpu", 173)]),
        ..Component::new(
            "The colour given seen through the world's media towards the sky, each over the span of the camera's ray its box holds: per channel c seen through the optical depth extinction times span towards the sky times the medium's scattering share; up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make)),
        )
    })
}
