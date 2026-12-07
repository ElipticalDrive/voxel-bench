//! The reference of blends of a view's colours with the frame before's: each channel to
//! `last + w (c - last)` with `w` the knob `weight` read as an f32 (as the techniques read
//! it, so they agree at every knob value), exactly (an f64 expansion of `last`,
//! `w c` and `-w last`, each product with its error by a fused multiply-add) and rounded to f32
//! once ([`field::mean::rounded_sum`]).
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    /// The knob `weight` as an f32, read as the techniques read it.
    weight: f32,
}

impl Node {
    fn channel(&self, c: f32, l: f32) -> f32 {
        let (c, l, w) = (f64::from(c), f64::from(l), f64::from(self.weight));
        let (wc, wl) = (w * c, w * l);
        field::mean::rounded_sum(&[l, wc, w.mul_add(c, -wc), -wl, -w.mul_add(l, -wl)])
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let last: &field::Value<Rgb> = io.input(1);
        let (w, rows) = (io.extent[0], io.rows);
        let pairs = colours.rows(w, rows).iter().zip(last.rows(w, rows));
        let out = Field { values: pairs.map(|(c, l)| [0, 1, 2].map(|i| self.channel(c[i], l[i]))).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: vec![KnobDecl { name: "weight", default: 0.25, doc: "the new frame's share of the blend (1: no history)", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each channel to last + weight · (colour - last), in f64.",
            mr_core::node_maker(|k| Box::new(Node { weight: k.get("weight") as f32 })),
        )
    }
}
