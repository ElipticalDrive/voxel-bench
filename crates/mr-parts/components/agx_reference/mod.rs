//! The reference of the AgX tone mapping over a field of colour, worked in f64 and rounded to
//! f32 once: the colour by the inset matrix, each channel (at least 1e-10) as log2 within
//! [-12.47393, 4.026069] scaled into [0, 1], through 15.5 x⁶ - 40.14 x⁵ + 31.96 x⁴ - 6.868 x³ +
//! 0.4298 x² + 0.1191 x - 0.00232 (Horner's form), by the inset's inverse, each channel at least
//! 0 raised to the power 2.2.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node<const H: u32>;

const INSET: [[f64; 3]; 3] = [
    [0.842479062253094, 0.0784335999999992, 0.0792237451477643],
    [0.0423282422610123, 0.878468636469772, 0.0791661274605434],
    [0.0423756549057051, 0.0784336, 0.879142973793104],
];

const OUTSET: [[f64; 3]; 3] = [
    [1.19687900512017, -0.0980208811401368, -0.0990297440797205],
    [-0.0528968517574562, 1.15190312990417, -0.0989611768448433],
    [-0.0529716355144438, -0.0980434501171241, 1.15107367264116],
];

/// The polynomial's coefficients from the highest power down.
const SIGMOID: [f64; 7] = [15.5, -40.14, 31.96, -6.868, 0.4298, 0.1191, -0.00232];

fn agx(c: Rgb) -> mr_core::Vec3 {
    let c = c.map(f64::from);
    let by = |m: &[[f64; 3]; 3], c: [f64; 3]| {
        m.map(|r| r.iter().zip(c).map(|(a, b)| a * b).sum::<f64>())
    };
    let (lo, hi) = (-12.47393, 4.026069);
    let s = by(&INSET, c).map(|v| {
        let x = (v.max(1e-10).log2().clamp(lo, hi) - lo) / (hi - lo);
        SIGMOID.iter().fold(0.0, |p, k| p * x + k)
    });
    by(&OUTSET, s).map(|v| v.max(0.0).powf(2.2) as f32)
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| Rgb::at::<H>(agx(*c)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "agx")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: AgX tone mapping, its matrices, log2 encoding, polynomial sigmoid and power 2.2 in f64.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H>))),
        )
    }
}
