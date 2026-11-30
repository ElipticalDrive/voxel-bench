//! The reference of a heightfield seen through a camera: each pixel's camera ray through the
//! shared reference walk over every cell of every column (in (z, y, x) order), up to 1000
//! along it; a miss where nothing is met.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera,
    field::{self, Field},
    heightfield,
    ray_query::{self, Hit},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let h: &heightfield::Value = io.input(1);
        let cells = heightfield::cells(&**h);
        let screen = io.screen;
        let out = Field::from_fn(screen, io.rows, |px| ray_query::nearest_cell(&cells, &cam.ray(px, screen), 1000.0).unwrap_or(Hit::MISS));
        io.put::<field::Value<Hit>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest column cell along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), heightfield::port("heightfield")],
        outputs: vec![field::port::<Hit>("hits")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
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
