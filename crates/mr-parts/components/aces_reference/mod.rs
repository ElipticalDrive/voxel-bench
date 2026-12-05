//! The reference of the fitted ACES curve over a field of colour: each channel `c` (negative ones
//! taken as 0) mapped to `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)`, taken into [0, 1],
//! worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node;

fn channel(c: f32) -> f32 {
    let c = (c as f64).max(0.0);
    (c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14)).clamp(0.0, 1.0) as f32
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| c.map(channel));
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
            "Reference: the fitted ACES curve per channel c >= 0, at most 1, in f64.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
