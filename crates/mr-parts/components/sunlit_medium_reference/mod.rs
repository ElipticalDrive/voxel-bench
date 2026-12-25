//! The reference of the view's colours seen through the world's media lit by its lights (node
//! type `medium`, subtype `medium` `seen_through`), its own march in f64: per pixel the colour c
//! given, the camera's ray reaching what the query meets ([`medium::length`], 128 on a miss);
//! each medium in the list's order taking the colour the one before gave: over the span from a
//! to b of the ray its box holds (clipped in f64, [`medium::span_exact`], S = b - a), per
//! channel the pixel is c exp(-tau) (tau the medium's optical depth over the span,
//! `Medium::depth_exact`, the world's description's: density S where it is even) plus, per light, its strength (at the span's middle) times the medium's scattering share times the
//! sum, over the parts i of `steps` equal parts of the span, of exp(-tau_i) - exp(-tau_(i + 1)),
//! tau_i the depth from a over S i / steps, times the share of the light seen from the part's middle,
//! every term in f64, rounded to f32
//! once per medium. A part's middle, the ray at a + S (i + 1/2) / steps, is computed in f64 and
//! rounded to f32 as its share is asked of the node giving the shares, one number or with the feature
//! `coloured_shadows` one per colour. It takes the technique's own parts, so its score shows rounding
//! (and a share asked at a point rounded otherwise flipping where a ray grazes an edge), nothing of
//! the march's sampling:
//! that the in-scattered light sums to the closed form 1 - exp(-density S) where the whole span
//! sees the light is its unit test's. Without the feature `media` the colour as it is.
//! A medium holding what it does not render (emission, an uneven phase, refraction) it refuses
//! ([`medium::renders`]), rather than ignore it.
mod known;
#[cfg(test)]
mod tests;


use crate::edges::{
    field,
    camera::Camera,
    light_share::{Coloured, Shares},
    ray_query::{Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
};
use crate::image::Rgb;
use crate::nodes::medium;
use mr_core::{Members, Component, DynNode, Io, Ray};

/// The most parts of a ray.
const MOST: u32 = 32;

/// The ray at `t`, in f64, rounded to f32.
fn at(ray: &Ray, t: f64) -> [f32; 3] {
    [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * t) as f32)
}

/// The share of the light scattered into `ray` per channel over the span from `a` of length
/// `s` through the medium `m`, by `steps` parts of it, in f64: of each part what is left of the
/// light at its start less what is left at its end, the depth up to each the medium's integral
/// (`Medium::depth_exact`), times the share of the light its middle sees, `shared(point)`.
fn scattered(ray: &Ray, a: f64, s: f64, m: &Medium, steps: u32, shared: impl Fn([f32; 3]) -> [f32; 3]) -> [f64; 3] {
    let n = f64::from(steps);
    let left = |i: f64| m.depth_exact(ray, a, s * i / n).map(|d| (-d).exp());
    let mut sum = [0.0; 3];
    for i in 0..steps {
        let seen = shared(at(ray, a + s * (f64::from(i) + 0.5) / n));
        let (from, to) = (left(f64::from(i)), left(f64::from(i + 1)));
        (0..3).for_each(|k| sum[k] += (from[k] - to[k]) * f64::from(seen[k]));
    }
    sum
}

/// The colour `c` seen along `ray`, reaching `length`, through the medium `m` lit by `ls`, of light
/// i of them the share `shared(i, point)` seen from a point.
#[allow(clippy::too_many_arguments)]
fn through(c: Rgb, ray: &Ray, length: f64, m: &Medium, steps: u32, ls: &[Light], faintest: f32, shared: &impl Fn(usize, [f32; 3]) -> [f32; 3]) -> Rgb {
    let Some((a, b)) = medium::span_exact(m, ray, length) else { return c };
    if m.extinction.iter().all(|&e| e <= 0.0) {
        return c;
    }
    let s = b - a;
    let middle = at(ray, a + s * 0.5);
    let kept = m.depth_exact(ray, a, s);
    let mut out = [0, 1, 2].map(|k| f64::from(c[k]) * (-kept[k]).exp());
    for (i, _, strength) in lights::reaching(ls, middle, faintest) {
        let lit = scattered(ray, a, s, m, steps, |p| shared(i, p));
        (0..3).for_each(|k| out[k] += f64::from(strength[k]) * f64::from(m.scattering[k]) * lit[k]);
    }
    Rgb(out.map(|x| x as f32))
}

/// The colour `c` seen along `ray`, up to what `query` meets, through every medium of `ms` in turn.
#[allow(clippy::too_many_arguments)]
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(
    c: Rgb, ray: &Ray, ms: &[Medium], steps: u32, ls: &[Light], faintest: f32, query: &Q, shared: impl Fn(usize, [f32; 3]) -> [f32; 3],
) -> Rgb {
    if let Some(m) = ms.iter().find(|m| !medium::renders(m)) {
        panic!("refused: a medium this reference does not render (emission, anisotropy or refraction): {m:?}");
    }
    let length = f64::from(medium::length(query, ray));
    ms.iter().fold(c, |c, m| through(c, ray, length, m, steps, ls, faintest, &shared))
}

/// The node: the parts of a ray, how strong a light counts (`lights::faintest`) and the features
/// it is made with.
pub struct Node {
    steps: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// `colour` per pixel, for scalar code built together: the colour given seen along the
/// camera's ray through the world's media where the node is made with them, else as it is;
/// generic over the camera, the query and the shares, each compiled in where the build gives it as
/// its provider's own value. The shares are given only with media.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, L: Shares + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>, f: F,
    ms: Option<&media::Value>,
) -> Rgb {
    let shared = |which, p| medium::share(share, f.holds::<Coloured>(), px, which, p);
    ms.map_or(*c, |ms| seen(*c, &cam.ray(px, extent), ms, node.steps, ls, node.faintest, query, shared))
}
crate::featured::featured!(colour<C: Camera, Q: RayQuery<Plain>, L: Shares>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>) -> Rgb; [media: medium::Mediated => ref ms: &media::Value, coloured_shadows: Coloured]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (steps, faintest, coloured) = (self.steps, self.faintest, self.features.holds::<Coloured>());
        medium::run_lit(io, self.features, |c, ray, i| {
            seen(c, ray, i.media, steps, i.lights, faintest, i.query, |which, p| medium::share(i.share, coloured, i.px, which, p))
        });
    }
}


pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports_lit(crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![medium::function("colour", vec!["scalar"])],
        code: vec![("scalar", crate::featured::featured_code!("colour"; [media, coloured_shadows]))],
        meta: &[("is", "reference"), ("medium", "seen_through")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, its own march in f64: the colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-density span), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-density span) of the span's parts, each times the share of the light seen from its middle, as the node giving the shares says; up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                let steps = (k.get("steps") as u32).clamp(1, MOST);
                Box::new(Node { steps, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
