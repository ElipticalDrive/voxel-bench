//! Post-processing: a bloom. Each channel's brightness above the knob `threshold`, max(c - t, 0),
//! is blurred by the separable kernel (1, 4, 6, 4, 1) / 16 along rows and then columns, a pixel
//! beyond the frame's edge taken as the edge's own, and added back to the colour. Reads its
//! input at the 5x5 pixels around its own (`Access::AtAny`), one function per pixel: per row of
//! the window the weighted sum along it, then those sums weighted, divided by 256 once, all in
//! f32; it differs from its reference's two passes in f64 by rounding steps.
//!
//! The colours are taken to lie on the frame's grid, row by row; nothing states that a field
//! read at any index has its reader's grid (a late edge's first frame gives an empty one), so a
//! pixel past the field's end is black.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

const KERNEL: [f32; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];

/// The bloomed colour of pixel `px` of `colours`, a frame `size` large, at threshold `t`.
#[inline]
fn glow(colours: &[Rgb], px: [u32; 2], size: [u32; 2], t: f32) -> Rgb {
    let near = |p: u32, d: i32, n: u32| (p as i32 + d).clamp(0, n as i32 - 1) as u32;
    let mut sum = [0.0_f32; 3];
    for (j, kj) in KERNEL.iter().enumerate() {
        let y = near(px[1], j as i32 - 2, size[1]);
        let mut row = [0.0_f32; 3];
        for (i, ki) in KERNEL.iter().enumerate() {
            let x = near(px[0], i as i32 - 2, size[0]);
            let c = colours.get((y * size[0] + x) as usize).copied().unwrap_or_default();
            row = [0, 1, 2].map(|k| row[k] + ki * (c[k] - t).max(0.0));
        }
        sum = [0, 1, 2].map(|k| sum[k] + kj * row[k]);
    }
    let c = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    [0, 1, 2].map(|k| c[k] + sum[k] / 256.0)
}

const WGSL: &str = "
fn $self.bright(x: u32, y: u32, screen: vec2<u32>, t: f32) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return max(vec3<f32>(c.x, c.y, c.z) - vec3<f32>(t), vec3<f32>(0.0));
}
fn $self.bloomed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let t = f32($knob.threshold);
    let kernel = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 5; j++) {
        let y = u32(clamp(i32(px.y) + j - 2, 0, i32(screen.y) - 1));
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 5; i++) {
            let x = u32(clamp(i32(px.x) + i - 2, 0, i32(screen.x) - 1));
            row = row + kernel[i] * $self.bright(x, y, screen, t);
        }
        sum = sum + kernel[j] * row;
    }
    let i = px.y * screen.x + px.x;
    var c = Rgb(0.0, 0.0, 0.0);
    if i < $count.colour { c = $any.colour(i); }
    return Rgb(c.x + sum.x / 256.0, c.y + sum.y / 256.0, c.z + sum.z / 256.0);
}
";

pub struct Node {
    /// The knob `threshold`.
    t: f32,
}

/// `bloomed` per pixel, for scalar code built together.
#[inline]
pub fn bloomed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    glow(&colours.values, px, size, node.t)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| glow(&colours.values, px, size, self.t));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("bloomed").carries("colour")],
        knobs: vec![KnobDecl { name: "threshold", default: 1.0, doc: "the brightness above which a channel blooms", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("bloomed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{bloomed}"))],
        meta: &[("is", "technique"), ("effect", "glow")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "A bloom: each channel's brightness above threshold blurred by (1, 4, 6, 4, 1) / 16 along rows and columns, added back.",
            mr_core::node_maker(|k| Box::new(Node { t: k.get("threshold") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{KERNEL, glow};

    /// Over random frames from 1x1 to 9x7 (half the pixels above the threshold), every pixel
    /// within 1e-5 (relative to the brightest) of two passes in f64 with the edge clamped.
    #[test]
    fn near_two_plain_passes() {
        let mut s = 0xdead_beef_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32
        };
        for (w, h) in [(1, 1), (2, 1), (5, 1), (9, 7), (3, 8)] {
            let colours: Vec<[f32; 3]> = (0..w * h).map(|_| [0, 1, 2].map(|_| next() * 4.0 - 1.0)).collect();
            let near = |p: i32, n: u32| p.clamp(0, n as i32 - 1) as u32;
            let bright = |x: u32, y: u32, k: usize| (colours[(y * w + x) as usize][k] as f64 - 1.0).max(0.0);
            for y in 0..h {
                for x in 0..w {
                    let got = glow(&colours, [x, y], [w, h], 1.0);
                    for k in 0..3 {
                        let mut sum = 0.0;
                        for j in 0..5 {
                            let yy = near(y as i32 + j - 2, h);
                            let row: f64 = (0..5).map(|i| KERNEL[i as usize] as f64 * bright(near(x as i32 + i - 2, w), yy, k) / 16.0).sum();
                            sum += KERNEL[j as usize] as f64 * row / 16.0;
                        }
                        let want = colours[(y * w + x) as usize][k] as f64 + sum;
                        assert!((got[k] as f64 - want).abs() < 1e-5 * 4.0, "{x}, {y} of {w}x{h}: {} against {want}", got[k]);
                    }
                }
            }
        }
        assert_eq!(glow(&[[3.0, 0.5, 1.0]], [0, 0], [1, 1], 1.0), [5.0, 0.5, 1.0]);
    }
}
