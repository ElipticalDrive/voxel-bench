//! What the world's media do to the light over a stretch of a ray, lit by the world's lights (node
//! type `medium_stretches`, subtype `scattering` `seen_through`, light shafts): of the medium asked, per
//! colour channel, tau(t, l) its optical depth over the stretch from t of length l
//! (`Medium::depth`, the world's description's: density l where it is even, whatever shape it has),
//! over the stretch from a of length S of the light it keeps exp(-tau(a, S)), and adds, per light
//! counting there, its strength (at the stretch's middle) times the medium's scattering share times
//! its s (of the medium it reads only the extinction, its thinning with height and the scattering
//! share), all summed by `crate::mean::Exact`. A light's s is its in-scattered share: the stretch
//! cut in `steps` equal parts, part i (from the eye) from t_i = a + S i / steps on, its share
//! e_i q_i of 1 - exp(-tau(a, S)), e_i = exp(-tau(a, S (i / steps))) and q_i =
//! `sky::seen_through::share`(tau(t_i, S / steps)), what the part takes away, without cancellation;
//! s the sum (`crate::mean::Exact`) over the parts, each times the share of the light seen from its
//! middle, the ray at a + S ((i + 1/2) / steps) (`sky::direct::at`): asked of the node giving the
//! shares (one number, or per colour with the feature `coloured_shadows`), so any technique for
//! shadows goes with it. The parts' shares telescope: where every part sees the whole light s is
//! 1 - exp(-tau(a, S)) up to rounding, the medium's closed form with the light scattered in. Without
//! the feature `lighting` it adds nothing: the lights and their shares are then no inputs.
//! Rounding: each share within a few steps of its value whatever the density (no difference of
//! near values), but the argument of each exponential is rounded, so the light seen through a
//! stretch keeps within 3 steps of the same sum in f64 below optical depth tau 1, 4 below 4,
//! beyond up to 3/2 tau (`BOUND`, asserted by its unit test); on a GPU its `exp` is not correctly
//! rounded (and its division not), a few steps more, and 2^17 where next to nothing is kept (below
//! about 1e-36, an optical depth past 80).
#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::edges::{
    light_share::{self, Coloured, Shares},
    medium_stretch::{self, Seen, Stretches},
    the_world::lighting::{lights, media, sky::Lighted},
};
use crate::nodes::medium_stretches::{self, LIGHTS, LIT, MEDIA, SHARE};
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The steps (f32s in between) the scalar march keeps within of its own sum in f64, by the
/// optical depth density S: 4 below 1, 5 below 4, beyond 3/2 density S and 1 (the argument of
/// each exponential rounded up to three times, each time off by half a step of it, so its value by
/// up to 3/2 density S steps where the farthest parts make the pixel).
#[cfg(test)]
const BOUND: fn(f64) -> u32 = |depth| if depth < 1.0 { 4 } else if depth < 4.0 { 5 } else { (1.5 * depth).ceil() as u32 + 1 };

const WGSL: &str = concat!(
    media::depth_wgsl!(),
    "
$with lighting
",
    lights::sum_wgsl!("lights", ", px: vec2<u32>, me: Medium, r: Ray, a: f32, span: f32", ", px, me, r, a, span"),
    "
$holds share.colour
fn $self.seen(px: vec2<u32>, p: vec3<f32>, which: u32) -> vec3<f32> { return $share.share(p, which, px).yzw; }
$else
fn $self.seen(px: vec2<u32>, p: vec3<f32>, which: u32) -> vec3<f32> { return vec3<f32>($share.share(p, which, px)); }
$end

// The shares of the parts of the stretch, each times the share of the light its middle sees.
fn $self.share(which: u32, li: Light, p: vec3<f32>, px: vec2<u32>, me: Medium, r: Ray, a: f32, span: f32) -> vec3<f32> {
    let count = clamp(u32($knob.steps), 1u, 32u);
    let n = f32(count);
    var sr: array<i32, 21>;
    var sg: array<i32, 21>;
    var sb: array<i32, 21>;
    for (var i = 0u; i < count; i++) {
        let q = r.origin + r.dir * (a + span * ((f32(i) + 0.5) / n));
        let seen = $self.seen(px, q, which);
        if (any(seen != vec3<f32>(0.0))) {
            let part = $self.media_depth(me, r, a + span * (f32(i) / n), span / n);
            let taken = vec3<f32>(lights_share(part.x), lights_share(part.y), lights_share(part.z));
            let e = exp(-$self.media_depth(me, r, a, span * (f32(i) / n))) * taken * seen;
            $self.exact_add(&sr, e.x, 1);
            $self.exact_add(&sg, e.y, 1);
            $self.exact_add(&sb, e.z, 1);
        }
    }
    return vec3<f32>($self.exact_sum(&sr), $self.exact_sum(&sg), $self.exact_sum(&sb));
}
$end

fn $self.stretch.seen(ray: Ray, start: f32, length: f32, which: u32, px: vec2<u32>) -> MediumSeen {",
    medium_stretches::found_wgsl!(),
    "    let kept = exp(-$self.media_depth(me, ray, start, length));
$with lighting
    let scattering = vec3<f32>(me.scattering_r, me.scattering_g, me.scattering_b);
    let middle = ray.origin + ray.dir * (start + length * 0.5);
    return MediumSeen(kept, $self.light_sum(middle, vec3<f32>(0.0), scattering, px, me, ray, start, length));
$else
    return MediumSeen(kept, vec3<f32>(0.0));
$end
}
"
);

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
    #[inline]
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        let Some(m) = medium_stretches::found(&self.media, which, length) else { return Seen::CLEAR };
        let Some((ls, share)) = &self.lit else { return medium_stretches::unlit(m, ray, from, length) };
        let coloured = self.features.holds::<Coloured>();
        medium_stretches::through(m, ray, from, length, self.steps, ls, self.faintest, |light, _, p| {
            light_share::per_colour(share, coloured, p, light, px)
        })
    }
}

/// Its media, for scalar code built together (the shares compiled in where the build gives them as
/// their provider's own value) and its node's own `call` alike.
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
        knobs: crate::edges::the_world::lighting::sky::knobs::LIT_MEDIUM.to_vec(),
        functions: vec![medium_stretches::function(vec!["scalar", "wgsl"], LIT)],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("stretch"; [coloured_shadows, lighting]))],
        meta: &[("is", "technique"), ("scattering", "seen_through")],
        // Of the light kept as fog's: 0 on a GPU for a number below 2^-126.
        // At the most steps none is stated: the middle of a part may lie a rounding step from the
        // reference's across the edge of an area light's shadow, so that part (1/32 of the light
        // scattered in) is dark in the one and lit in the other; one such traced has its middle at y =
        // 2.243013, the reference's at 2.2430131. No rounding of the sum, and any count of parts can
        // meet an edge so; the more parts, the likelier.
        loss: mr_core::Loss::RoundingAt(
            &[("cpu", 212), ("gpu", 750552)],
            &[(mr_core::Departs::Knob("steps", 1.0), &[("cpu", 212), ("gpu", 750552)])],
        ),
        ..Component::new(
            "The world's media lit by its lights over a stretch of a ray: exp(-optical depth) of the light kept, and each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the stretch's parts scattered in, each times the share of the light seen from its middle, as the node giving the shares says; without lighting nothing is scattered in.",
            mr_core::node_maker(|k| {
                Box::new(Node { steps: medium_stretches::steps(k), faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
