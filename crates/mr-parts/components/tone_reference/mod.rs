//! The reference of tone curves over a field of colour: each channel `c` (negative ones taken
//! as 0) mapped to `c (1 + c / w²) / (1 + c)` with `w` the knob `white`, worked in f64 and
//! rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    white: f64,
}

impl Node {
    fn channel(&self, c: f32) -> f32 {
        let c = (c as f64).max(0.0);
        (c * (1.0 + c / (self.white * self.white)) / (1.0 + c)) as f32
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let out = Field { values: colours.rows(io.extent[0], io.rows).iter().map(|c| c.map(|c| self.channel(c))).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: each channel c >= 0 to c (1 + c / white²) / (1 + c), in f64.",
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: vec![KnobDecl { name: "white", default: 2.0, doc: "the brightness the curve maps to 1", modes: &[] }],
        functions: vec![FnDecl {
            name: "toned",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { white: k.get("white") })),
        code: vec![],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
