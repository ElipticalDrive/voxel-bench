//! Post-processing: temporal accumulation with variance clipping (Salvi, "An Excursion in
//! Temporal Supersampling", GDC 2016). Over the 3x3 pixels around the pixel (a pixel beyond the
//! frame's edge taken as the edge's own, one past the field's end black, as bloom) the mean
//! `mu` and `sigma = sqrt(max(E[c^2] - mu^2, 0))` per channel; the history `last` outside the
//! box `mu +- gamma sigma` is clipped along the line towards `mu` (not per channel, which keeps
//! its hue): `v = last - mu`, `k` the largest of `|v| / (gamma sigma)` over the channels
//! ([`crate::FAR`] where sigma is 0 and v not), and `h = mu + v / k` where `k > 1`, else `h = last`.
//! Then each channel goes to `h + w (c - h)`, rounded once ([`crate::blend::blend`]). Its
//! reference is variance_clip_reference (subtype `rejection` `variance_clip`), worked in f64;
//! here the mean, the variance (as the mean squared distance from the mean), its root and `h`
//! are taken in double-f32 ([`crate::double`]), as one f32 loses the variance of nearly equal
//! colours (a difference of nearly equal sums), so `h` is the f64 one to about an f32 step. Reads the colours at any index (`Access::AtAny`).

use crate::blend::blend;
use crate::double::{self, Double};
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The history `last` clipped into the box `mu +- gamma sigma` of the 9 colours, towards `mu`:
/// `k` the largest `|v| / (gamma sigma)` over the channels (taken in f32: it only chooses the
/// channel `a` and whether `k > 1`), then `h = mu + v gamma sigma_a / |v_a|` in double-f32, on
/// channel `a` the face itself (0 where `sigma_a` is: `mu`).
#[inline]
fn clip(mean: [Double; 3], sigma: [Double; 3], last: &Rgb, gamma: f32) -> Rgb {
    let v = [0, 1, 2].map(|k| double::add_f32(double::neg(mean[k]), last[k]));
    let d = sigma.map(|s| double::mul(s, Double::of(gamma)));
    let (mut k, mut a) = (0.0_f32, 0);
    for i in 0..3 {
        let u = if d[i].hi == 0.0 { if v[i].hi == 0.0 { 0.0 } else { crate::FAR } } else { v[i].hi.abs() / d[i].hi };
        if u > k {
            k = u;
            a = i;
        }
    }
    if k <= 1.0 {
        return *last;
    }
    let far = double::abs(v[a]);
    Rgb([0, 1, 2].map(|i| double::narrow(double::add(mean[i], double::mul(d[a], double::quotient(v[i], far))))))
}

/// The pixel `px` of a `size` frame blended with `last` clipped to its 3x3 neighbourhood.
#[inline]
fn clipped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32, gamma: f32) -> Rgb {
    let mut near = [[0.0_f32; 9]; 3];
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = field::clamped_at(colours, px, [dx, dy], size);
            for k in 0..3 {
                near[k][(3 * (dy + 1) + dx + 1) as usize] = c[k];
            }
        }
    }
    let mean = near.map(|n| double::mean(&n));
    let sigma = [0, 1, 2].map(|k| double::sqrt(double::variance(&near[k], mean[k])));
    let h = clip(mean, sigma, last, gamma);
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    Rgb([0, 1, 2].map(|k| blend(own[k], h[k], w)))
}

const WGSL: &str = concat!(
    crate::blend::blend_wgsl!(),
    crate::double::double_wgsl!(9),
    "
fn $self.colour_at(x: u32, y: u32, screen: vec2<u32>) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return vec3<f32>(c.x, c.y, c.z);
}
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    let gamma = f32($knob.gamma);
    var near: array<array<f32, 9>, 3>;
    for (var j = 0; j < 3; j++) {
        for (var i = 0; i < 3; i++) {
            let q = clamped_px(px, vec2<i32>(i - 1, j - 1), screen);
            let c = $self.colour_at(q.x, q.y, screen);
            for (var k = 0; k < 3; k++) {
                near[k][3 * j + i] = c[k];
            }
        }
    }
    var mean: array<vec2<f32>, 3>;
    var d: array<vec2<f32>, 3>;
    var v: array<vec2<f32>, 3>;
    let l = vec3<f32>(last.x, last.y, last.z);
    var k = 0.0;
    var a = 0;
    for (var i = 0; i < 3; i++) {
        mean[i] = $self.df_mean(near[i]);
        let sigma = $self.df_sqrt($self.df_variance(near[i], mean[i]));
        d[i] = $self.df_mul(sigma, vec2<f32>(gamma, 0.0));
        v[i] = $self.df_add_f32($self.df_neg(mean[i]), l[i]);
        var u = abs(v[i].x) / d[i].x;
        if d[i].x == 0.0 {
            u = 0.0;
            if v[i].x != 0.0 { u = FAR; }
        }
        if u > k {
            k = u;
            a = i;
        }
    }
    var h = l;
    if k > 1.0 {
        let far = $self.df_abs(v[a]);
        for (var i = 0; i < 3; i++) {
            h[i] = $self.df_narrow($self.df_add(mean[i], $self.df_mul(d[a], $self.df_quotient(v[i], far))));
        }
    }
    let own = $self.colour_at(px.x, px.y, screen);
    return Rgb($self.blend(own.x, h.x, w), $self.blend(own.y, h.y, w), $self.blend(own.z, h.z, w));
}
"
);

pub struct Node {
    /// The knob `weight`.
    w: f32,
    /// The knob `gamma`.
    gamma: f32,
}

/// `blended` per pixel, for scalar code built together.
#[inline]
pub fn blended(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, last: &Rgb) -> Rgb {
    clipped(&colours.values, px, size, last, node.w, node.gamma)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| clipped(c, px, size, last, self.w, self.gamma));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: [
            &crate::edges::field::knobs::HISTORY[..],
            &[KnobDecl { name: "gamma", default: 1.0, doc: "the box's half width in standard deviations of the 3x3 colours", ..Default::default() }],
        ]
        .concat(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique"), ("rejection", "variance_clip")],
        // Rounding: `h` in double-f32 lies about 2^-44 from the f64 one, a step off where that
        // straddles an f32 rounding boundary (every key equal on cpu and gpu when stated).
        loss: mr_core::Loss::Rounding(&[("cpu", 1), ("gpu", 1)]),
        ..Component::new(
            "Temporal accumulation with variance clipping: last frame's colour clipped towards the 3x3 mean into mean +- gamma sigma, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32, gamma: k.get("gamma") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::clipped;
    use crate::blend::blend;
    use crate::same_bits::{Made, same_bits};

    /// Where `last` is the mean of the 3x3 colours, the box changes nothing: the shared exact blend.
    #[test]
    fn inside_the_box_is_the_blend() {
        let make = |m: &mut Made, _: usize| {
            let cs: Vec<Rgb> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).map(Rgb).collect();
            let mean = Rgb([0, 1, 2].map(|k| cs.iter().map(|c| c[k]).sum::<f32>() / 9.0));
            (cs, mean, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| clipped(cs, [1, 1], [3, 3], last, *w, 1.0).map(f32::to_bits);
        let reference = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| [0, 1, 2].map(|k| blend(cs[4][k], last[k], *w).to_bits());
        same_bits(3000, 7, make, ours, reference);
    }

    #[test]
    fn hand_cases() {
        let half = vec![Rgb([0.5_f32; 3]); 9];
        // sigma 0, last off the mean: clipped onto it.
        let out = clipped(&half, [1, 1], [3, 3], &Rgb([1.0; 3]), 0.25, 1.0);
        for c in *out {
            assert!((c - 0.5).abs() < 1e-6, "{c}");
        }
        // alternating 0 and 1 (mean 4/9 or 5/9), last the mean: kept.
        let alt: Vec<Rgb> = (0..9).map(|i| [(i % 2) as f32; 3]).map(Rgb).collect();
        let mu = 4.0_f32 / 9.0;
        let last = Rgb([mu; 3]);
        let out = clipped(&alt, [1, 1], [3, 3], &last, 0.0, 1.0);
        assert_eq!(out, last);
        // a 1x1 frame: its colour nine times.
        assert!(clipped(&[Rgb([0.5; 3])], [0, 0], [1, 1], &Rgb([1.0; 3]), 0.0, 1.0)[0] > 0.499);
    }
}
