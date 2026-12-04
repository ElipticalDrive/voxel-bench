//! Post-processing: the fitted ACES curve (Narkowicz's fit of the ACES filmic tone mapping) over
//! a field of colour, each channel `c` (negative ones taken as 0) mapped to
//! `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)` and taken into [0, 1]: 0 stays 0, the curve
//! reaches 1 near c = 10.4 and stays there. Worked in f32 in this order; it differs from its
//! reference's once-rounded f64 by rounding steps.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// One channel through the curve.
#[inline]
fn channel(c: f32) -> f32 {
    let c = c.max(0.0);
    (c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14)).clamp(0.0, 1.0)
}

const WGSL: &str = "
fn $self.channel(c0: f32) -> f32 {
    let c = max(c0, 0.0);
    return clamp(c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14), 0.0, 1.0);
}
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    return Rgb($self.channel(c.x), $self.channel(c.y), $self.channel(c.z));
}
";

pub struct Node;

/// `toned` per pixel, for scalar code built together.
#[inline]
pub fn toned(_: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    c.map(channel)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let out = Field { values: colours.rows(io.extent[0], io.rows).iter().map(|c| c.map(channel)).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("toned", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{toned}"))],
        meta: &[("is", "technique"), ("effect", "aces")],
        ..Component::new(
            "The fitted ACES curve: each channel c >= 0 to c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14), at most 1.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::channel;

    /// Over a few thousand inputs up to 16 (zero, negatives, the clamp), within 4 rounding steps
    /// of the once-rounded f64 curve.
    #[test]
    fn within_rounding_of_the_plain_curve() {
        let mut s = 0x7f4a_7c15_u32;
        let mut inputs = vec![0.0, -1.0, 1.0, 0.5, 10.0, 1e-30, 1e6];
        for _ in 0..5000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            inputs.push((s as f32 / u32::MAX as f32) * 17.0 - 1.0);
        }
        for &c in &inputs {
            let x = (c as f64).max(0.0);
            let b = (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) as f32;
            let a = channel(c);
            assert!((a.to_bits() as i64 - b.to_bits() as i64).abs() <= 4, "c {c}: {a} against {b}");
        }
    }
}
