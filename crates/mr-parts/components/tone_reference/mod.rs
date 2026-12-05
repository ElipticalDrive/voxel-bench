//! The reference of tone curves over a field of colour: each channel `c` (negative ones taken
//! as 0) mapped to `c (1 + c / w²) / (1 + c)` with `w` the knob `white`, worked in f64 and
//! rounded to f32 once.
mod known;

use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io, KnobDecl};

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
        field::map::run(io, |_, c: &Rgb| c.map(|c| self.channel(c)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: vec![KnobDecl { name: "white", default: 2.0, doc: "the brightness the curve maps to 1", ..Default::default() }],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "curve")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each channel c >= 0 to c (1 + c / white²) / (1 + c), in f64.",
            mr_core::node_maker(|k| Box::new(Node { white: k.get("white") })),
        )
    }
}
