//! The view's colours seen through the world's media lit by its lights (node type `medium`,
//! subtype `medium` `seen_through`, light shafts): per pixel the colour c given, the camera's ray
//! reaching as far as the query meets something ([`medium::length`], [`medium::FAR`] on a miss),
//! each medium in the list's order taking the colour the one before gave: over the span of the
//! ray its box holds ([`medium::span`], from a to b, S = b - a), per colour channel, tau(t, l)
//! the medium's optical depth over the stretch from t of length l (`Medium::depth`, the world's
//! description's: density l where it is even, whatever shape it has), the pixel is
//! c exp(-tau(a, S)) plus, per light counting there, its strength (at the span's middle) times the medium's
//! scattering share times its S (of the medium it reads only the box, the extinction, its
//! thinning with height and the scattering share), all summed by `crate::mean::Exact`. A
//! light's S is its in-scattered share: the span cut in `steps` equal parts, part i (from the
//! eye) from t_i = a + S i / steps on, its share e_i q_i of 1 - exp(-tau(a, S)), e_i =
//! exp(-tau(a, S (i / steps))) and q_i = `sky::seen_through::share`(tau(t_i, S / steps)), what
//! the part takes away, without cancellation; S the sum (`crate::mean::Exact`) over the parts,
//! each times the share of the light seen from its middle, the ray at a + S ((i + 1/2) / steps)
//! (`sky::sun::at`): asked of the node giving the shares (one number, or per colour with the feature
//! `coloured_shadows`), so any technique for shadows goes with it. The parts' shares telescope:
//! where every part sees the whole light S is 1 - exp(-tau(a, S)) up to rounding, the medium's closed form with the
//! light scattered in.
//! Density 0 through the same arithmetic (exp(0) = 1, q = 0): the colour given bit for bit.
//! Rounding: each share within a few steps of its value whatever the density (no difference of
//! near values), but the argument of each exponential is rounded, so the scalar pixel keeps
//! within 3 steps of the same sum in f64 below optical depth tau 1, 4 below 4, beyond up
//! to 3/2 tau (`BOUND`, asserted by its unit test); on a GPU its `exp` is not correctly
//! rounded (and its division not), a few steps more. Without the feature `media` the colour as
//! it is. Scalar by its node object (its query read as one of plain hits); WGSL calling the
//! query as primary rays do.
#[cfg(test)]
mod tests;


use crate::edges::{
    field,
    camera::Camera,
    light_share::{Coloured, Shares},
    ray_query::{Plain, RayQuery},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky,
};
use crate::image::Rgb;
use crate::nodes::medium;
use mr_core::{Members, Component, DynNode, Io, Ray};

/// The steps (f32s in between) the scalar march keeps within of its own sum in f64, by the
/// optical depth density S: 3 below 1, 4 below 4, beyond 3/2 density S (the argument of each
/// exponential rounded up to three times, each time off by half a step of it, so its value by
/// up to 3/2 density S steps where the farthest parts make the pixel).
#[cfg(test)]
const BOUND: fn(f64) -> u32 = |depth| if depth < 1.0 { 3 } else if depth < 4.0 { 4 } else { (1.5 * depth).ceil() as u32 };

/// The same per pixel, in WGSL.
const WGSL: &str = concat!(
    media::depth_wgsl!(),
    "
$with media
",
    lights::sum_wgsl!("lights", ", px: vec2<u32>, me: Medium, r: Ray, a: f32, span: f32", ", px, me, r, a, span"),
    "
$holds share.colour
fn $self.seen(px: vec2<u32>, p: vec3<f32>, which: u32) -> vec3<f32> { return $share.share(p, which, px).yzw; }
$else
fn $self.seen(px: vec2<u32>, p: vec3<f32>, which: u32) -> vec3<f32> { return vec3<f32>($share.share(p, which, px)); }
$end

// The shares of the parts of the span, each times the share of the light its middle sees.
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

fn $self.shafts(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    var o = vec3<f32>(c.x, c.y, c.z);
$with media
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
        let span = b - a;
        let kept = o * exp(-$self.media_depth(me, r, a, span));
        let scattering = vec3<f32>(me.scattering_r, me.scattering_g, me.scattering_b);
        o = $self.light_sum(r.origin + r.dir * (a + span * 0.5), kept, scattering, px, me, r, a, span);
    }
$end
    return Rgb(o.x, o.y, o.z);
}
"
);

/// The node: the parts of a ray, how strong a light counts (`lights::faintest`) and the features
/// it is made with.
pub struct Node {
    steps: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// `shafts` per pixel, for scalar code built together: the colour given seen along the
/// camera's ray through the world's media where the node is made with them, else as it is;
/// generic over the camera, the query and the shares, each compiled in where the build gives it as
/// its provider's own value. The shares are given only with media.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shafts<C: Camera + ?Sized, Q: RayQuery<Plain> + ?Sized, L: Shares + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>, f: F,
    ms: Option<&media::Value>,
) -> Rgb {
    ms.map_or(*c, |ms| seen(node, px, *c, &cam.ray(px, extent), ms, ls, query, share, f.holds::<Coloured>()))
}
crate::featured::featured!(shafts<C: Camera, Q: RayQuery<Plain>, L: Shares>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    ls: &lights::Value, cam: &C, query: &Q, share: Option<&L>) -> Rgb; [media: medium::Mediated => ref ms: &media::Value, coloured_shadows: Coloured]);

/// The colour `c` of pixel `px` seen along `ray` through every medium of `ms` in turn, each part of
/// the ray seeing of a light the share `share` says, each colour's own where `coloured`.
#[allow(clippy::too_many_arguments)]
fn seen<Q: RayQuery<Plain> + ?Sized, L: Shares + ?Sized>(
    node: &Node, px: [u32; 2], c: Rgb, ray: &Ray, ms: &[Medium], ls: &[Light], query: &Q, share: Option<&L>, coloured: bool,
) -> Rgb {
    medium::seen(c, ray, ms, node.steps, ls, node.faintest, query, |which, _, p| medium::share(share, coloured, px, which, p))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let coloured = self.features.holds::<Coloured>();
        medium::run_lit(io, self.features, |c, ray, i| seen(self, i.px, c, ray, i.media, i.lights, i.query, i.share, coloured));
    }
}


pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports_lit(sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![medium::function("shafts", vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("shafts"; [media, coloured_shadows]))],
        meta: &[("is", "technique"), ("medium", "seen_through")],
        // Rounding: by the optical depth, in the light's own steps 3 below 1, 4 below 4, beyond
        // 3/2 tau (scalar, `BOUND`), fewer in the colour's, which below 1 are those of 1; on
        // a GPU a few more (its exp and division not correctly rounded), and under a point light's
        // inverse-square term the point's other rounding there: 45 steps seen on llvmpipe, 38 on
        // NVIDIA; at the fewest steps 65 on NVIDIA, 50 on llvmpipe. On the CPU 15, 21 at the fewest:
        // the inverse-square term magnifying the f32 rounding of the march's point, and the depth's
        // own rounding (within 5 steps of its integral) moving exp(-tau) by tau times that. At the
        // most steps none is stated: one pixel is 14957 steps off (on the CPU and NVIDIA), the
        // others below 64, more than a colour's form lets a writer state. It is no rounding of the
        // sum: the middle of one part of its ray is at y = 2.243013, the reference's a rounding step
        // on at 2.2430131, and between the two runs the edge of an area light's shadow, so that part
        // (1/32 of the light scattered in) is dark in the one and lit in the other. Any count of parts
        // can meet an edge so; the more parts, the likelier.
        loss: mr_core::Loss::RoundingAt(
            &[("cpu", 15), ("gpu", 45)],
            &[(mr_core::Departs::Knob("steps", 1.0), &[("cpu", 21), ("gpu", 65)])],
        ),
        ..Component::new(
            "The colour given seen through the world's media, each over the span of the camera's ray its box holds: times exp(-optical depth), plus each light's strength times the medium's scattering share times the shares of 1 - exp(-optical depth) of the span's parts, each times the share of the light seen from its middle, as the node giving the shares says; up to what the query meets, a far distance on a miss.",
            mr_core::node_maker(|k| {
                Box::new(Node { steps: medium::steps(k), faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
