//! The reference of the world's media lit by its lights over a stretch of a ray (node type
//! `medium_stretches`, subtype `scattering` `seen_through`), its own march in f64: of the medium asked,
//! over the stretch from a of length S, per channel the light kept exp(-tau) (tau the medium's
//! optical depth over it, `Medium::depth_exact`, the world's description's: density S where it is
//! even), and with the feature `lighting` alone (else none, the lights and their shares then no
//! inputs) the light added per light its strength (at the stretch's middle) times the medium's
//! scattering share times the sum, over the parts i of `steps` equal parts of the stretch, of
//! exp(-tau_i) - exp(-tau_(i + 1)), tau_i the depth from a over S i / steps, times the share of the
//! light seen from the part's middle, every term in f64, each number rounded to f32 once. A part's
//! middle, the ray at a + S (i + 1/2) / steps, is computed in f64 and rounded to f32 as its share is
//! asked of the node giving the shares, one number or with the feature `coloured_shadows` one per
//! colour. It takes the technique's own parts, so its score shows rounding (and a share asked at a
//! point rounded otherwise flipping where a ray grazes an edge), nothing of the march's sampling:
//! that the in-scattered light sums to the closed form 1 - exp(-density S) where the whole stretch
//! sees the light is its unit test's. A medium holding what it does not render (emission, an uneven
//! phase, refraction) it refuses ([`medium_stretches::rendered`]), rather than ignore it.
mod known;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::edges::{
    light_share::{self, Coloured, Shares},
    medium_stretch::{self, Seen, Stretches},
    the_world::lighting::{lights::{self, Light}, media::{self, Medium}, sky::Lighted},
};
use crate::nodes::medium_stretches::{self, LIGHTS, LIT, MEDIA, SHARE};
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The most parts of a stretch.
const MOST: u32 = 32;

/// The ray at `t`, in f64, rounded to f32.
fn at(ray: &Ray, t: f64) -> [f32; 3] {
    [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * t) as f32)
}

/// The share of the light scattered into `ray` per channel over the stretch from `a` of length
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

/// What the medium `m` does over the stretch of `ray` from `a` of length `s` without lighting: of the
/// light it keeps exp(-its depth), and adds none.
fn unlit(ray: &Ray, a: f64, s: f64, m: &Medium) -> Seen {
    Seen { kept: m.depth_exact(ray, a, s).map(|d| (-d).exp() as f32), ..Seen::CLEAR }
}

/// What the medium `m` lit by `ls` does over the stretch of `ray` from `a` of length `s`, of light
/// i of them the share `shared(i, point)` seen from a point.
#[allow(clippy::too_many_arguments)]
fn through(ray: &Ray, a: f64, s: f64, m: &Medium, steps: u32, ls: &[Light], faintest: f32, shared: impl Fn(usize, [f32; 3]) -> [f32; 3]) -> Seen {
    let mut added = [0.0; 3];
    for (i, _, strength) in lights::reaching(ls, at(ray, a + s * 0.5), faintest) {
        let lit = scattered(ray, a, s, m, steps, |p| shared(i, p));
        (0..3).for_each(|k| added[k] += f64::from(strength[k]) * f64::from(m.scattering[k]) * lit[k]);
    }
    Seen { added: added.map(|x| x as f32), ..unlit(ray, a, s, m) }
}

/// The node: the parts of a stretch, how strong a light counts (`lights::faintest`) and the
/// features it is made with.
pub struct Node {
    steps: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// Its media lit by the world's lights and the shares seen of them (only with lighting), asked over
/// any stretch.
pub struct Marched<L, F> {
    media: media::Value,
    lit: Option<(lights::Value, L)>,
    steps: u32,
    faintest: f32,
    features: F,
}

impl<L: Shares, F: Members> Stretches for Marched<L, F> {
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        let Some(m) = medium_stretches::rendered(&self.media, which, length) else { return Seen::CLEAR };
        let (from, length) = (f64::from(from), f64::from(length));
        let Some((ls, share)) = &self.lit else { return unlit(ray, from, length, m) };
        let shared = |light, p| light_share::per_colour(share, self.features.holds::<Coloured>(), p, light, px);
        through(ray, from, length, m, self.steps, ls, self.faintest, shared)
    }
}

/// Its media, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn stretch<L: Shares, F: Members>(node: &Node, media: &media::Value, ls: Option<&lights::Value>, share: Option<L>, features: F) -> Marched<L, F> {
    Marched { media: Arc::clone(media), lit: ls.cloned().zip(share), steps: node.steps, faintest: node.faintest, features }
}
crate::featured::featured!(stretch<L: Shares>(node: &Node, media: &media::Value, ls: Option<&lights::Value>, share: Option<L>) -> Marched<L, F>;
    [coloured_shadows: Coloured, lighting: Lighted]; open);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let share = io.input_if::<light_share::Value>(SHARE).cloned();
        let marched = stretch(self, io.input(MEDIA), io.input_if(LIGHTS), share, self.features);
        medium_stretch::put(io, 0, marched);
    }
}

pub type Is<'s> = crate::nodes::medium_stretches::MediumStretches<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium_stretches::ports_lit(),
        outputs: vec![medium_stretches::stretch().carries("share")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![medium_stretches::function(vec!["scalar"], LIT)],
        code: vec![("scalar", crate::featured::featured_code!("stretch"; [coloured_shadows, lighting]))],
        meta: &[("is", "reference"), ("scattering", "seen_through")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, its own march in f64: the world's media lit by its lights over a stretch of a ray: exp(-optical depth) of the light kept, and each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the stretch's parts scattered in, each times the share of the light seen from its middle, as the node giving the shares says; without lighting nothing is scattered in.",
            mr_core::node_maker(|k| {
                let steps = (k.get("steps") as u32).clamp(1, MOST);
                Box::new(Node { steps, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
