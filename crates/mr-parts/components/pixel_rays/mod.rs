//! The reference of primary rays: each pixel's camera ray asked of the query, up to 1000
//! along it; a miss where nothing is met.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera,
    field::{self, Field},
    ray_query::{self, Hit},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query: &ray_query::Value = io.input(1);
        let screen = io.screen;
        let out = Field::from_fn(screen, io.rows, |px| query.cast(&cam.ray(px, screen), 1000.0).unwrap_or(Hit::MISS));
        io.put::<field::Value<Hit>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the query's answer along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), ray_query::port("query")],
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
