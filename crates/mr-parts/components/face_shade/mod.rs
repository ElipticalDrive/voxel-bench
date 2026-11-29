//! Shading by material and face direction only: no lights, no shadows. Sky where nothing was
//! hit.
use std::sync::Arc;

use crate::edges::{
    field::{self, Field},
    ray_query::Hit,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Port, Read, Rgb, Write};

const SKY: Rgb = [0.55, 0.7, 0.9];

/// The function per pixel.
fn shade(hit: &Option<Hit>) -> Rgb {
    let Some(h) = hit else { return SKY };
    let base: Rgb = match h.material {
        1 => [0.45, 0.6, 0.3],
        2 => [0.35, 0.5, 0.25],
        3 => [0.6, 0.55, 0.5],
        4 => [0.8, 0.3, 0.25],
        5 => [0.3, 0.4, 0.75],
        _ => [0.7, 0.7, 0.7],
    };
    let light = match h.normal {
        [0, 0, 0] | [0, 1, 0] => 1.0,
        [0, -1, 0] => 0.45,
        [_, 0, 0] => 0.8,
        _ => 0.65,
    };
    base.map(|c| c * light)
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: &field::Value<Option<Hit>> = io.input(0);
        let out = Field { screen: hits.screen, values: hits.values.iter().map(shade).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Colour from the material, darkened by the face's direction; sky on a miss.",
        inputs: vec![Port::of::<field::Value<Option<Hit>>>("hits")],
        outputs: vec![Port::of::<field::Value<Rgb>>("colour")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
    }
}
