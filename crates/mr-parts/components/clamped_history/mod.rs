//! Post-processing: temporal accumulation with neighbourhood clamping (Karis, "High Quality
//! Temporal Supersampling", SIGGRAPH 2014; Lottes' TXAA). Last frame's colour is clamped per
//! channel into the range (min, max) of the current frame's 3x3 pixels around the pixel (a
//! pixel beyond the frame's edge taken as the edge's own, one past the field's end black, as
//! bloom), so stale history is cut off; then each channel goes to `h + w (c - h)` with `h` the
//! clamped history and `w` the knob `weight`: one difference, one product, one sum of f32.
//! Lossy by design: equal to the reference's plain blend where the history lies inside the
//! neighbourhood's range. Reads the colours at any index (`Access::AtAny`); the late edge gives
//! `last` (a grid of black in the first frame).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// One channel `c` blended with the clamped history `h` by the new frame's share `w`.
#[inline]
fn channel(c: f32, h: f32, w: f32) -> f32 {
    h + w * (c - h)
}

/// The pixel `px` of a `size` frame blended with `last` clamped into its 3x3 neighbourhood.
#[inline]
fn clamped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32) -> Rgb {
    let near = |p: u32, d: i32, n: u32| (p as i32 + d).clamp(0, n as i32 - 1) as u32;
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for dy in -1..=1 {
        let y = near(px[1], dy, size[1]);
        for dx in -1..=1 {
            let x = near(px[0], dx, size[0]);
            let c = colours.get((y * size[0] + x) as usize).copied().unwrap_or_default();
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    [0, 1, 2].map(|k| channel(own[k], last[k].clamp(lo[k], hi[k]), w))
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
    var lo = vec3<f32>(3.0e38);
    var hi = vec3<f32>(-3.0e38);
    for (var j = 0; j < 3; j++) {
        let y = u32(clamp(i32(px.y) + j - 1, 0, i32(screen.y) - 1));
        for (var i = 0; i < 3; i++) {
            let x = u32(clamp(i32(px.x) + i - 1, 0, i32(screen.x) - 1));
            let c = $self.colour_at(x, y, screen);
            lo = min(lo, c);
            hi = max(hi, c);
        }
    }
    let own = $self.colour_at(px.x, px.y, screen);
    let h = clamp(vec3<f32>(last.x, last.y, last.z), lo, hi);
    return Rgb(h.x + w * (own.x - h.x), h.y + w * (own.y - h.y), h.z + w * (own.z - h.z));
}
";

pub struct Node {
    /// The knob `weight`.
    w: f32,
}

/// `blended` per pixel, for scalar code built together.
#[inline]
pub fn blended(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, last: &Rgb) -> Rgb {
    clamped(&colours.values, px, size, last, node.w)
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
            clamped(&colours.values, px, size, &lasts[at - 1], self.w)
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: vec![KnobDecl { name: "weight", default: 0.25, doc: "the new frame's share of the blend (1: no history)", ..Default::default() }],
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
            "Temporal accumulation with neighbourhood clamping: last frame's colour clamped into the 3x3 range of the colours, blended in by weight (lossy: the reference does not clamp).",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::clamped;
    use mr_testing::same_bits::{Made, same_bits};

    /// The pattern's blend: one difference, one product, one sum of f32.
    fn plain(c: f32, l: f32, w: f32) -> f32 {
        l + w * (c - l)
    }

    /// Where `last` is one of the 3x3 colours, the box changes nothing: the plain f32 blend.
    #[test]
    fn inside_the_box_is_the_plain_blend() {
        let make = |m: &mut Made, _: usize| {
            let cs: Vec<[f32; 3]> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).collect();
            let last = [0, 1, 2].map(|k| cs[m.below(9) as usize][k]);
            (cs, last, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(cs, last, w): &(Vec<[f32; 3]>, [f32; 3], f32)| clamped(cs, [1, 1], [3, 3], last, *w).map(f32::to_bits);
        let reference = |(cs, last, w): &(Vec<[f32; 3]>, [f32; 3], f32)| [0, 1, 2].map(|k| plain(cs[4][k], last[k], *w).to_bits());
        same_bits(3000, 7, make, ours, reference);
    }

    #[test]
    fn hand_cases() {
        let half = vec![[0.5_f32; 3]; 9];
        assert_eq!(clamped(&half, [1, 1], [3, 3], &[1.0; 3], 0.25), [0.5; 3]);
        assert_eq!(clamped(&[[0.5; 3]], [0, 0], [1, 1], &[1.0; 3], 0.25), [0.5; 3]);
        assert_eq!(clamped(&[[1.0; 3]], [0, 0], [1, 1], &[0.0; 3], 0.25), [1.0; 3]);
    }
}
