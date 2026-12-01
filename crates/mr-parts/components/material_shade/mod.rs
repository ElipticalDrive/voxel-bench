//! The reference of shading hits: a colour per material, scaled by the side the face looks
//! to (up and none 1, sideways along x 0.8, along z 0.65, down 0.45); sky on a miss.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    ray_query::Hit,
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

const SKY: Rgb = [0.55, 0.7, 0.9];
/// Materials 1 to 5; any other is grey.
const MATERIALS: [Rgb; 5] = [[0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5], [0.8, 0.3, 0.25], [0.3, 0.4, 0.75]];
const GREY: Rgb = [0.7, 0.7, 0.7];

fn colour(h: &Hit) -> Rgb {
    if h.material == 0 {
        return SKY;
    }
    let base = MATERIALS.get(h.material as usize - 1).copied().unwrap_or(GREY);
    let light = match h.normal {
        [0, 0, 0] | [0, 1, 0] => 1.0,
        [0, -1, 0] => 0.45,
        [1, 0, 0] | [-1, 0, 0] => 0.8,
        _ => 0.65,
    };
    base.map(|c| c * light)
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: &field::Value<Hit> = io.input(0);
        let out = Field { values: hits.rows(io.extent[0], io.rows).iter().map(colour).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: colour by material and face direction; sky on a miss.",
        inputs: vec![field::port::<Hit>("hits"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        role: mr_core::Role::Reference,
        known: known::answers,
    }
}
