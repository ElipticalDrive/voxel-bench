//! The reference of the fitted ACES curve over a field of colour: each channel `c` (negative ones
//! taken as 0) mapped to `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)`, taken into [0, 1],
//! worked in f32 in the order written, each product, sum and quotient one correctly rounded
//! operation (the constants f32 too).
mod known;

use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node;

fn channel(c: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    let numerator = c * (2.51 * c + 0.03);
    let denominator = c * (2.43 * c + 0.59) + 0.14;
    (numerator / denominator).clamp(0.0, 1.0)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| Rgb(c.map(channel)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "aces")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the fitted ACES curve per channel c >= 0, at most 1, in f32 operation by operation.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
