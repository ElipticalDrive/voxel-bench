//! Post-processing: a tone curve over a field of colour, each channel `c` (negative ones taken
//! as 0) mapped to `c (1 + c / w²) / (1 + c)`, `w` the knob `white`: 0 stays 0, `w` becomes 1,
//! brighter ones go above 1 ever more slowly. Only additions, products and quotients of f32,
//! in this order, so every API that rounds them correctly gives the same words.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// One channel through the curve whose white is `w2` squared.
#[inline]
fn channel(c: f32, w2: f32) -> f32 {
    let c = c.max(0.0);
    c * (1.0 + c / w2) / (1.0 + c)
}

const WGSL: &str = "
fn $self.channel(c0: f32, w2: f32) -> f32 {
    let c = max(c0, 0.0);
    return c * (1.0 + c / w2) / (1.0 + c);
}
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let w = f32($knob.white);
    let w2 = w * w;
    return Rgb($self.channel(c.x, w2), $self.channel(c.y, w2), $self.channel(c.z, w2));
}
";

pub struct Node {
    /// The knob `white`, squared.
    w2: f32,
}

/// `toned` per pixel, for scalar code built together.
#[inline]
pub fn toned(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    c.map(|c| channel(c, node.w2))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let out = Field { values: colours.rows(io.extent[0], io.rows).iter().map(|c| c.map(|c| channel(c, self.w2))).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "A tone curve: each channel c >= 0 to c (1 + c / white²) / (1 + c); white becomes 1.",
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: vec![KnobDecl { name: "white", default: 2.0, doc: "the brightness the curve maps to 1", modes: &[] }],
        functions: vec![FnDecl {
            name: "toned",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| {
            let w = k.get("white") as f32;
            Box::new(Node { w2: w * w })
        }),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{toned}"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
