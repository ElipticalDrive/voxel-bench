//! The reference heightfield query: every cell of every column, in (z, y, x) order, through
//! the edge type's shared reference walk (the nearest box along the ray).
mod known;

use crate::edges::{
    heightfield,
    ray_query::{self, Hit, Orient, RayQuery},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Cells(Vec<([i32; 3], u16)>);

impl<O: Orient> RayQuery<O> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        ray_query::nearest_cell(&self.0, ray, tmax)
    }
}

/// Whether its query's hits hold the orientation.
struct Node(bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let h: &heightfield::Value = io.input(0);
        let cells = heightfield::cells(&**h);
        ray_query::put(io, 0, self.0, Cells(cells));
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
        new: |k| Box::new(Node(k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: Default::default(),
    }
}
