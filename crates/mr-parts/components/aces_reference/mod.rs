//! The reference of the fitted ACES curve over a field of colour: each channel `c` (negative ones
//! taken as 0) mapped to `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)`, taken into [0, 1],
//! worked in f64 and rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node;

fn channel(c: f32) -> f32 {
    let c = (c as f64).max(0.0);
    (c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14)).clamp(0.0, 1.0) as f32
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
            apis: vec!["scalar"],
            ..FnDecl::new("toned", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "aces")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the fitted ACES curve per channel c >= 0, at most 1, in f64.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
