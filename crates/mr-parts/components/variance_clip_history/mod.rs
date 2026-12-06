//! Post-processing: temporal accumulation with variance clipping (Salvi, "An Excursion in
//! Temporal Supersampling", GDC 2016). Over the 3x3 pixels around the pixel (a pixel beyond the
//! frame's edge taken as the edge's own, one past the field's end black, as bloom) the mean
//! `mu` and `sigma = sqrt(max(E[c^2] - mu^2, 0))` per channel; the history `last` outside the
//! box `mu +- gamma sigma` is clipped along the line towards `mu` (not per channel, which keeps
//! its hue): `v = last - mu`, `k` the largest of `|v| / (gamma sigma)` over the channels
//! ([`crate::FAR`] where sigma is 0 and v not), and `h = mu + v / k` where `k > 1`, else `h = last`.
//! Then each channel goes to `h + w (c - h)` in f32 as the plain blend. Lossy by design: equal
//! to the reference's plain blend where the history lies inside the box. Reads the colours at
//! any index (`Access::AtAny`).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// One channel `c` blended with the (clipped) history `h` by the new frame's share `w`.
#[inline]
fn channel(c: f32, h: f32, w: f32) -> f32 {
    h + w * (c - h)
}

/// The history `last` clipped into the box `mu +- gamma sigma` of the 9 colours, towards `mu`.
#[inline]
fn clip(mean: [f32; 3], sigma: [f32; 3], last: &Rgb, gamma: f32) -> Rgb {
    let v = [0, 1, 2].map(|k| last[k] - mean[k]);
    let mut k = 0.0_f32;
    for i in 0..3 {
        let d = gamma * sigma[i];
        let u = if d == 0.0 { if v[i] == 0.0 { 0.0 } else { crate::FAR } } else { v[i].abs() / d };
        k = k.max(u);
    }
    if k > 1.0 { [0, 1, 2].map(|i| mean[i] + v[i] / k) } else { *last }
}

/// The pixel `px` of a `size` frame blended with `last` clipped to its 3x3 neighbourhood.
#[inline]
fn clipped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32, gamma: f32) -> Rgb {
    let near = |p: u32, d: i32, n: u32| (p as i32 + d).clamp(0, n as i32 - 1) as u32;
    let mut sum = [0.0_f32; 3];
    let mut sq = [0.0_f32; 3];
    for dy in -1..=1 {
        let y = near(px[1], dy, size[1]);
        for dx in -1..=1 {
            let x = near(px[0], dx, size[0]);
            let c = colours.get((y * size[0] + x) as usize).copied().unwrap_or_default();
            for k in 0..3 {
                sum[k] += c[k];
                sq[k] += c[k] * c[k];
            }
        }
    }
    let mean = sum.map(|s| s / 9.0);
    let sigma = [0, 1, 2].map(|k| (sq[k] / 9.0 - mean[k] * mean[k]).max(0.0).sqrt());
    let h = clip(mean, sigma, last, gamma);
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    [0, 1, 2].map(|k| channel(own[k], h[k], w))
}

const WGSL: &str = "
fn $self.colour_at(x: u32, y: u32, screen: vec2<u32>) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return vec3<f32>(c.x, c.y, c.z);
}
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    let gamma = f32($knob.gamma);
    var sum = vec3<f32>(0.0);
    var sq = vec3<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        let y = u32(clamp(i32(px.y) + j - 1, 0, i32(screen.y) - 1));
        for (var i = 0; i < 3; i++) {
            let x = u32(clamp(i32(px.x) + i - 1, 0, i32(screen.x) - 1));
            let c = $self.colour_at(x, y, screen);
            sum = sum + c;
            sq = sq + c * c;
        }
    }
    let mean = sum / 9.0;
    let sigma = sqrt(max(sq / 9.0 - mean * mean, vec3<f32>(0.0)));
    let l = vec3<f32>(last.x, last.y, last.z);
    let v = l - mean;
    let d = gamma * sigma;
    var k = 0.0;
    for (var a = 0; a < 3; a++) {
        var u = abs(v[a]) / d[a];
        if d[a] == 0.0 {
            u = 0.0;
            if v[a] != 0.0 { u = FAR; }
        }
        k = max(k, u);
    }
    var h = l;
    if k > 1.0 { h = mean + v / k; }
    let own = $self.colour_at(px.x, px.y, screen);
    return Rgb(h.x + w * (own.x - h.x), h.y + w * (own.y - h.y), h.z + w * (own.z - h.z));
}
";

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
        let colours: &field::Value<Rgb> = io.input(0);
        let last: &field::Value<Rgb> = io.input(1);
        let (size, rows) = (io.extent, io.rows);
        let lasts = last.rows(size[0], rows);
        let mut at = 0;
        let out = Field::from_fn(size, rows, |px| {
            at += 1;
            clipped(&colours.values, px, size, &lasts[at - 1], self.w, self.gamma)
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: vec![
            KnobDecl { name: "weight", default: 0.25, doc: "the new frame's share of the blend (1: no history)", ..Default::default() },
            KnobDecl { name: "gamma", default: 1.0, doc: "the box's half width in standard deviations of the 3x3 colours", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Temporal accumulation with variance clipping: last frame's colour clipped towards the 3x3 mean into mean +- gamma sigma, blended in by weight (lossy: the reference does not clip).",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32, gamma: k.get("gamma") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::clipped;
    use mr_testing::same_bits::{Made, same_bits};

    /// The pattern's blend: one difference, one product, one sum of f32.
    fn plain(c: f32, l: f32, w: f32) -> f32 {
        l + w * (c - l)
    }

    /// Where `last` is the mean of the 3x3 colours, the box changes nothing: the plain blend.
    #[test]
    fn inside_the_box_is_the_plain_blend() {
        let make = |m: &mut Made, _: usize| {
            let cs: Vec<[f32; 3]> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).collect();
            let mean = [0, 1, 2].map(|k| cs.iter().map(|c| c[k]).sum::<f32>() / 9.0);
            (cs, mean, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(cs, last, w): &(Vec<[f32; 3]>, [f32; 3], f32)| clipped(cs, [1, 1], [3, 3], last, *w, 1.0).map(f32::to_bits);
        let reference = |(cs, last, w): &(Vec<[f32; 3]>, [f32; 3], f32)| [0, 1, 2].map(|k| plain(cs[4][k], last[k], *w).to_bits());
        same_bits(3000, 7, make, ours, reference);
    }

    #[test]
    fn hand_cases() {
        let half = vec![[0.5_f32; 3]; 9];
        // sigma 0, last off the mean: clipped onto it.
        let out = clipped(&half, [1, 1], [3, 3], &[1.0; 3], 0.25, 1.0);
        for c in out {
            assert!((c - 0.5).abs() < 1e-6, "{c}");
        }
        // alternating 0 and 1 (mean 4/9 or 5/9), last the mean: kept.
        let alt: Vec<[f32; 3]> = (0..9).map(|i| [(i % 2) as f32; 3]).collect();
        let mu = 4.0_f32 / 9.0;
        let last = [mu; 3];
        let out = clipped(&alt, [1, 1], [3, 3], &last, 0.0, 1.0);
        assert_eq!(out, last);
        // a 1x1 frame: its colour nine times.
        assert!(clipped(&[[0.5; 3]], [0, 0], [1, 1], &[1.0; 3], 0.0, 1.0)[0] > 0.499);
    }
}
