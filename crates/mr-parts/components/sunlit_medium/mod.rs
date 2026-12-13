//! The view's colours seen through the world's media lit by its lights (node type `medium`,
//! subtype `medium` `seen_through`, light shafts): per pixel the colour c given, the camera's ray
//! reaching as far as the query meets something ([`medium::length`], [`medium::FAR`] on a miss),
//! each medium in the list's order taking the colour the one before gave: over the span of the
//! ray its box holds ([`medium::span`], from a to b, S = b - a), per colour channel (density its
//! extinction there), the pixel is c exp(-density S) plus, per light, its strength (at the
//! span's middle) times the medium's scattering share times its S (of the medium it reads only
//! the box, the extinction and the scattering share),
//! all summed by `crate::mean::Exact`. A light's S is its in-scattered share: the span cut in
//! `steps` equal parts, part i (from the eye) from a + S i / steps to a + S (i + 1) / steps, its
//! share e_i q of 1 - exp(-density S), e_i = exp(-density (S (i / steps))) and q =
//! `sky::seen_through::share`(density (S / steps)), 1 - exp(-density S / steps) without
//! cancellation; S the sum (`crate::mean::Exact`) over the parts seen: those whose middle, the
//! ray at a + S ((i + 1/2) / steps) (`sky::sun::at`), sends one shadow ray towards the light
//! meeting nothing before it. The shares telescope: where every part is seen S is
//! 1 - exp(-density S) up to rounding, the medium's closed form with the light scattered in.
//! Density 0 through the same arithmetic (exp(0) = 1, q = 0): the colour given bit for bit.
//! Rounding: each share within a few steps of its value whatever the density (no difference of
//! near values), but the argument of each exponential is rounded, so the scalar pixel keeps
//! within 3 steps of the same sum in f64 below optical depth density S 1, 4 below 4, beyond up
//! to 3/2 density S (`BOUND`, asserted by its unit test); on a GPU its `exp` is not correctly
//! rounded (and its division not), a few steps more. Without the feature `media` the colour as
//! it is. Scalar by its node object (its query read as one of plain hits); WGSL calling the
//! query as primary rays do.
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use crate::edges::{
    field,
    camera::Camera,
    ray_query::{Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky::{self, sun},
};
use crate::image::Rgb;
use crate::nodes::medium;
use mr_core::{Component, DynNode, Io, Ray};

/// The most parts of a ray.
const MOST: u32 = 32;
/// The steps (f32s in between) the scalar march keeps within of its own sum in f64, by the
/// optical depth density S: 3 below 1, 4 below 4, beyond 3/2 density S (the argument of each
/// exponential rounded up to three times, each time off by half a step of it, so its value by
/// up to 3/2 density S steps where the farthest parts make the pixel).
#[cfg(test)]
const BOUND: fn(f64) -> u32 = |depth| if depth < 1.0 { 3 } else if depth < 4.0 { 4 } else { (1.5 * depth).ceil() as u32 };

/// The colour `c` seen along `ray`, reaching `length`, through the medium `m` lit by `ls` in
/// `steps` parts, by a query of hits holding `I`.
fn through<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, length: f32, m: &Medium, steps: u32, ls: &[Light], query: &Q) -> Rgb {
    let Some((a, b)) = medium::span(m, ray, length) else { return c };
    let span = b - a;
    let density = m.extinction.map(|e| e.max(0.0));
    let n = steps as f32;
    let q = density.map(|d| sky::seen_through::share(d * (span / n)));
    let mut sums = [crate::mean::Exact::default(); 3];
    (0..3).for_each(|k| sums[k].add(c[k] * (-density[k] * span).exp(), 1));
    for li in ls {
        let mut shares = [crate::mean::Exact::default(); 3];
        for i in 0..steps {
            let p = sun::at(ray, a + span * ((i as f32 + 0.5) / n));
            if query.cast(&Ray { origin: p, dir: lights::toward(li, p) }, lights::reach(li, p)).is_none() {
                (0..3).for_each(|k| shares[k].add((-density[k] * (span * (i as f32 / n))).exp() * q[k], 1));
            }
        }
        let s = lights::strength(li, sun::at(ray, a + span * 0.5));
        (0..3).for_each(|k| sums[k].add(s[k] * m.scattering[k] * shares[k].sum(), 1));
    }
    Rgb(sums.map(|e| e.sum()))
}

/// The colour `c` seen along `ray` through every medium of `ms` in turn.
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, ms: &[Medium], steps: u32, ls: &[Light], query: &Q) -> Rgb {
    let length = medium::length(query, ray);
    ms.iter().fold(c, |c, m| through(c, ray, length, m, steps, ls, query))
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!(
    crate::mean::exact_wgsl!(),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.shafts(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    var o = vec3<f32>(c.x, c.y, c.z);
$with media
    let r = $camera.ray(px, screen);
    let h = $query.cast(r, 1000.0);
    var length = 128.0;
    if (h.material != 0u) { length = h.t; }
    let count = clamp(u32($knob.steps), 1u, 32u);
    let n = f32(count);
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
        let span = b - a;
        let density = max(vec3<f32>(me.extinction_r, me.extinction_g, me.extinction_b), vec3<f32>(0.0));
        let fade = exp(-density * span);
        let q = vec3<f32>(lights_share(density.x * (span / n)), lights_share(density.y * (span / n)), lights_share(density.z * (span / n)));
        var er: array<i32, 21>;
        var eg: array<i32, 21>;
        var eb: array<i32, 21>;
        $self.exact_add(&er, o.x * fade.x, 1);
        $self.exact_add(&eg, o.y * fade.y, 1);
        $self.exact_add(&eb, o.z * fade.z, 1);
        for (var j = 0u; j < $count.lights; j++) {
            let li = $any.lights(j);
            var sr: array<i32, 21>;
            var sg: array<i32, 21>;
            var sb: array<i32, 21>;
            for (var i = 0u; i < count; i++) {
                let p = r.origin + r.dir * (a + span * ((f32(i) + 0.5) / n));
                if ($self.shadow(p, li, light_toward(li, p)) == 1.0) {
                    let e = exp(-density * (span * (f32(i) / n))) * q;
                    $self.exact_add(&sr, e.x, 1);
                    $self.exact_add(&sg, e.y, 1);
                    $self.exact_add(&sb, e.z, 1);
                }
            }
            let s = light_strength(li, r.origin + r.dir * (a + span * 0.5));
            $self.exact_add(&er, s.x * me.scattering_r * $self.exact_sum(&sr), 1);
            $self.exact_add(&eg, s.y * me.scattering_g * $self.exact_sum(&sg), 1);
            $self.exact_add(&eb, s.z * me.scattering_b * $self.exact_sum(&sb), 1);
        }
        o = vec3<f32>($self.exact_sum(&er), $self.exact_sum(&eg), $self.exact_sum(&eb));
    }
$end
    return Rgb(o.x, o.y, o.z);
}
"
);

/// The node: the parts of a ray.
pub struct Node<F> {
    steps: u32,
    features: PhantomData<F>,
}

/// `shafts` per pixel, for scalar code built together: the colour given seen along the
/// camera's ray through the world's media where the node is made with them, else as it is;
/// generic over the camera and the query, either compiled in where the build gives it as its
/// provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shafts<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, F: Set>(
    node: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, _: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(*c, &cam.ray(px, extent), ms, node.steps, ls, query))
}
crate::featured::featured!(shafts<C: Camera, Q: RayQuery<Plain>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], c: &Rgb,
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
        inputs: medium::ports(sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![medium::function("shafts", vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("shafts"; [media]))],
        meta: &[("is", "technique"), ("medium", "seen_through")],
        // Rounding: by the optical depth, 3 steps below 1, 4 below 4, beyond 3/2 density S
        // (scalar, `BOUND`); on a GPU a few more (its exp and division not correctly rounded),
        // and under a point light's inverse-square term the point's other rounding there. On
        // the CPU 3 steps under a point light (light_mix): conditioning, not rounding, the
        // inverse-square term magnifying the f32 rounding of the march's point.
        loss: mr_core::Loss::Rounding(&[("cpu", 3), ("gpu", 124)]),
        ..Component::new(
            "The colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-density span), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-density span) of the span's parts whose middle sees the light; up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                let steps = (k.get("steps") as u32).clamp(1, MOST);
                mr_core::pick_with::<holds::Features, _>(k, Make(steps))
            }),
        )
    })
}
