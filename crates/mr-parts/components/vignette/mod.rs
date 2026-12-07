//! Post-processing: a vignette, darkening each pixel by its distance from the frame's centre.
//! With the pixel's centre at u, v in (-1, 1) across the frame's width and height (u =
//! (2x + 1 - w) / w), its squared distance d² = (u² + v²) / 2 is 1 at the corners, and its colour is
//! scaled by max(0, 1 - s d²), `s` the knob `strength` (0: unchanged; 1: corners black).
//! Colours are scaled as they are, negative ones too. Worked in f32 in this order, each
//! quotient, product and sum one correctly rounded operation (in WGSL the quotients by `divide`
//! and the sums by `exact_sum2`, which no compiler fuses into a product): the words of its
//! reference.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The scale of pixel `px` of a frame `size` large at strength `s`.
#[inline]
fn scale(px: [u32; 2], size: [u32; 2], s: f32) -> f32 {
    let at = |i: usize| (2.0 * px[i] as f32 + 1.0 - size[i] as f32) / size[i] as f32;
    let (u, v) = (at(0), at(1));
    (1.0 - s * ((u * u + v * v) * 0.5)).max(0.0)
}

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    "
fn $self.vignetted(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let size = vec2<f32>(screen);
    let uv = 2.0 * vec2<f32>(px) + 1.0 - size;
    let u = $self.divide(uv.x, size.x);
    let v = $self.divide(uv.y, size.y);
    let d = $self.exact_sum2(u * u, v * v) * 0.5;
    let k = max($self.exact_sum2(1.0, -(f32($knob.strength) * d)), 0.0);
    return Rgb(c.x * k, c.y * k, c.z * k);
}
"
);

pub struct Node {
    /// The knob `strength`.
    s: f32,
}

/// `vignetted` per pixel, for scalar code built together.
#[inline]
pub fn vignetted(node: &Node, px: [u32; 2], size: [u32; 2], c: &Rgb) -> Rgb {
    let k = scale(px, size, node.s);
    c.map(|c| c * k)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let (size, w) = (io.extent, io.extent[0]);
        let out = Field::from_fn(size, io.rows, |px| vignetted(self, px, size, &colours.values[(px[1] * w + px[0]) as usize]));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("vignetted").carries("colour")],
        knobs: vec![KnobDecl { name: "strength", default: 0.5, doc: "how dark the corners become (1: black)", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("vignetted", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{vignetted}"))],
        meta: &[("is", "technique"), ("effect", "vignetting")],
        ..Component::new(
            "A vignette: each pixel's colour scaled by max(0, 1 - strength · d²), d² 1 at the corners.",
            mr_core::node_maker(|k| Box::new(Node { s: k.get("strength") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::scale;

    /// Over every pixel of frames from 1x1 to 33x20 at three strengths, within 4 rounding steps
    /// of the f64 scale (or 1e-6 of it near 0).
    #[test]
    fn within_rounding_of_the_plain_scale() {
        for (w, h) in [(1, 1), (2, 2), (4, 1), (33, 20), (7, 13)] {
            for s in [0.5_f32, 1.0, 0.0] {
                for y in 0..h {
                    for x in 0..w {
                        let at = |p: u32, n: u32| (p as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                        let (u, v) = (at(x, w), at(y, h));
                        let b = (1.0 - s as f64 * (u * u + v * v) / 2.0).max(0.0) as f32;
                        let a = scale([x, y], [w, h], s);
                        let steps = (a.to_bits() as i64 - b.to_bits() as i64).abs();
                        assert!(steps <= 4 || (a - b).abs() < 1e-6, "{x}, {y} of {w}x{h} at {s}: {a} against {b}");
                    }
                }
            }
        }
        assert_eq!(scale([0, 0], [1, 1], 0.5), 1.0);
        assert_eq!(scale([0, 0], [2, 2], 0.5), 0.875);
    }
}
