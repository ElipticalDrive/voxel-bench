//! The reference heightfield query: every cell of every column, in (z, y, x) order, through
//! the edge type's shared reference walk (the nearest box along the ray).
mod known;

use std::sync::Arc;

use crate::edges::{
    heightfield,
    ray_query::{self, Hit, RayQuery},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Cells(Vec<([i32; 3], u16)>);

impl RayQuery for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
        ray_query::nearest_cell(&self.0, ray, tmax)
    }
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let h: &heightfield::Value = io.input(0);
        let cells = heightfield::cells(&**h);
        io.put::<ray_query::Value>(0, Arc::new(Cells(cells)));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest box of every column's cells along the ray.",
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        standing: mr_core::Standing::Reference,
        known: known::answers,
        cases: Default::default(),
    }
}
