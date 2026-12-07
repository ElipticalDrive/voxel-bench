//! Post-processing: contrast-adaptive sharpening of one finished image. Per channel, a pixel's
//! value c and its four neighbours' (n, s, w, e) give the cross's minimum and maximum and its
//! contrast (max - min) / (|max| + |min|), 0 to 1 at any brightness; the pixel is pushed away
//! from its neighbours' mean by k = `strength` · (1 - `adapt` · contrast), so less where the
//! cross's contrast is already high, and held within the cross's range: clamp(c + k · (c - ((n +
//! s) + (w + e)) / 4), min, max), no ringing past it; a flat cross (max = min) gives c. A pixel
//! beyond the frame's edge is the edge's own; one past the colours' end is black. `strength` 0
//! gives the input back exactly. One function per pixel reading the cross (`Access::AtAny`),
//! in f32 in this order, each quotient, product and sum one correctly rounded operation (in
//! WGSL the sums by `exact_sum2` and the quotient by `divide`, which no compiler contracts or
//! rounds otherwise): the words of its reference. Every comparison is of exact values (minima,
//! maxima, the clamp, the flat cross), so no rounding turns a choice. The weight is one
//! quotient, `strength` · ((|max| + |min| - `adapt` · (max - min)) / (|max| + |min|)), whose
//! numerator is exactly 0 where the weight is (`adapt` 1, a cross reaching 0) and never below.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The sharpened colour of pixel `px` of `colours`, a frame `size` large, with the knobs of
/// `node`.
#[inline]
fn sharpen(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let at = |dx: i32, dy: i32| field::clamped_at(colours, px, [dx, dy], size);
    let c = at(0, 0);
    if node.strength == 0.0 {
        return c;
    }
    let (n, s, w, e) = (at(0, -1), at(0, 1), at(-1, 0), at(1, 0));
    [0, 1, 2].map(|k| {
        let hi = c[k].max(n[k]).max(s[k]).max(w[k]).max(e[k]);
        let lo = c[k].min(n[k]).min(s[k]).min(w[k]).min(e[k]);
        if hi == lo {
            return c[k];
        }
        let sum = hi.abs() + lo.abs();
        let weight = node.strength * ((sum - node.adapt * (hi - lo)) / sum);
        let d = c[k] - 0.25 * ((n[k] + s[k]) + (w[k] + e[k]));
        (c[k] + weight * d).max(lo).min(hi)
    })
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    "fn $self.channel(c: f32, n: f32, s: f32, w: f32, e: f32, strength: f32, adapt: f32) -> f32 {
    let hi = max(max(max(max(c, n), s), w), e);
    let lo = min(min(min(min(c, n), s), w), e);
    if hi == lo {
        return c;
    }
    let sum = $self.exact_sum2(abs(hi), abs(lo));
    let spread = $self.exact_sum2(hi, -lo);
    let weight = strength * $self.divide($self.exact_sum2(sum, -(adapt * spread)), sum);
    let mean = 0.25 * $self.exact_sum2($self.exact_sum2(n, s), $self.exact_sum2(w, e));
    let d = $self.exact_sum2(c, -mean);
    return min(max($self.exact_sum2(c, weight * d), lo), hi);
}

fn $self.sharpened(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let strength = f32($knob.strength);
    if strength == 0.0 {
        return Rgb(c.x, c.y, c.z);
    }
    let n = $self.at(px, 0, -1, screen);
    let s = $self.at(px, 0, 1, screen);
    let w = $self.at(px, -1, 0, screen);
    let e = $self.at(px, 1, 0, screen);
    let a = f32($knob.adapt);
    let r = vec3<f32>($self.channel(c.x, n.x, s.x, w.x, e.x, strength, a),
        $self.channel(c.y, n.y, s.y, w.y, e.y, strength, a),
        $self.channel(c.z, n.z, s.z, w.z, e.z, strength, a));
    return Rgb(r.x, r.y, r.z);
}
"
);

pub struct Node {
    /// The knob `strength`, from 0 to [`STRONGEST`].
    strength: f32,
    /// The knob `adapt`, from 0 to 1.
    adapt: f32,
}

/// The largest strength a knob gives.
const STRONGEST: f64 = 4.0;

/// `sharpened` per pixel, for scalar code built together.
#[inline]
pub fn sharpened(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    sharpen(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| sharpen(&colours.values, px, size, self));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("sharpened").carries("colour")],
        knobs: vec![
            KnobDecl {
                name: "strength",
                default: 0.5,
                doc: "how far a pixel is pushed from its neighbours' mean, 0 to 4, before it is held within its cross's range (0: unchanged)",
                ..Default::default()
            },
            KnobDecl {
                name: "adapt",
                default: 1.0,
                doc: "how much the push fades with the cross's contrast (max - min) / (|max| + |min|), 0 to 1: weighed by 1 - adapt · contrast (0: the same everywhere; 1: none at a contrast of 1, a cross reaching 0)",
                ..Default::default()
            },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("sharpened", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{sharpened}"))],
        meta: &[("is", "technique"), ("effect", "sharpening")],
        ..Component::new(
            "Contrast-adaptive sharpening: each channel pushed from its neighbours' mean, less where the cross's contrast is high, held within the cross's range.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    strength: k.get("strength").clamp(0.0, STRONGEST) as f32,
                    adapt: k.get("adapt").clamp(0.0, 1.0) as f32,
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, field, sharpen};

    /// Random colours from -1 to 3 in frames from 1x1 to 9x7.
    fn frames() -> Vec<([u32; 2], Vec<[f32; 3]>)> {
        let mut s = 0x1234_5678_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32
        };
        let sizes = [[1, 1], [2, 1], [5, 1], [9, 7], [3, 8]];
        let mut colour = || [0, 1, 2].map(|_| next() * 4.0 - 1.0);
        sizes.map(|[w, h]| ([w, h], (0..w * h).map(|_| colour()).collect())).to_vec()
    }

    /// `strength` 0 gives every pixel back bit for bit; the defaults change many, each channel
    /// within its cross's range.
    #[test]
    fn it_stays_in_range_and_its_off_value_gives_the_input_back() {
        let (on, off) = (Node { strength: 4.0, adapt: 0.25 }, Node { strength: 0.0, adapt: 1.0 });
        let mut changed = 0;
        for (size, colours) in frames() {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let at = |dx, dy| field::clamped_at(&colours, [x, y], [dx, dy], size);
                    let c = at(0, 0);
                    let got = sharpen(&colours, [x, y], size, &off);
                    assert_eq!(got.map(f32::to_bits), c.map(f32::to_bits));
                    let got = sharpen(&colours, [x, y], size, &on);
                    let cross = [c, at(0, -1), at(0, 1), at(-1, 0), at(1, 0)];
                    for k in 0..3 {
                        let lo = cross.iter().map(|v| v[k]).fold(f32::INFINITY, f32::min);
                        let hi = cross.iter().map(|v| v[k]).fold(f32::NEG_INFINITY, f32::max);
                        assert!(lo <= got[k] && got[k] <= hi, "{x}, {y}: {got:?} out of the cross");
                    }
                    changed += (got != c) as u32;
                }
            }
        }
        assert!(changed > 30, "{changed} changed");
    }

    /// A bright pixel on a grey field: pushed past the cross's maximum, held there, its
    /// neighbours held at the minimum; on black (a contrast of 1) `adapt` 1 leaves no push.
    #[test]
    fn a_dot_is_held_at_the_cross_range() {
        let (g, b, z) = ([0.25; 3], [0.5; 3], [0.0; 3]);
        let colours = vec![g, g, g, g, b, g, g, g, g];
        let on = Node { strength: 1.0, adapt: 1.0 };
        let got = |colours: &[[f32; 3]], i: u32| sharpen(colours, [i % 3, i / 3], [3, 3], &on);
        // The middle: contrast 1/3, weight 2/3, d = 1/4: above 1/2, held.
        assert_eq!(got(&colours, 4), b);
        // The north: d = 1/4 - (1/4 + 1/2 + 1/4 + 1/4) / 4 = -1/16: below 1/4, held.
        assert_eq!(got(&colours, 1), g);
        // A corner: its cross is flat, unchanged.
        assert_eq!(got(&colours, 0), g);
        let on_black = vec![z, z, z, z, b, z, z, z, z];
        assert_eq!(got(&on_black, 4), b);
    }

    /// A ramp in one row, 1/4 3/8 3/4: its middle pixel (contrast 1/2, weight 1/2) is pushed by
    /// half its distance from the mean 7/16, to 11/32, inside its range; exact in f32.
    #[test]
    fn a_ramp_is_pushed_inside_its_range() {
        let colours: Vec<[f32; 3]> = [0.25, 0.375, 0.75].map(|v| [v; 3]).to_vec();
        let on = Node { strength: 1.0, adapt: 1.0 };
        assert_eq!(sharpen(&colours, [1, 0], [3, 1], &on), [0.34375; 3]);
    }

    /// A black pixel between lit ones at `adapt` 1: its cross reaches 0 (a contrast of 1), its
    /// weight is exactly 0 and it stays black, whatever the division's rounding.
    #[test]
    fn black_between_lit_pixels_stays_black() {
        let colours: Vec<[f32; 3]> = [0.7, 0.0, 1.3].map(|v| [v; 3]).to_vec();
        let on = Node { strength: 4.0, adapt: 1.0 };
        assert_eq!(sharpen(&colours, [1, 0], [3, 1], &on).map(f32::to_bits), [0; 3]);
    }
}
