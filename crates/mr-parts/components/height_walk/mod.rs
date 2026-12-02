//! The reference heightfield query: every cell of every column, in (z, y, x) order, through
//! the edge type's shared reference walk (the nearest box along the ray).
mod known;

use crate::edges::{
    heightfield,
    ray_query::{self, Allowed, Hit, Orient, RayQuery, Rules},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
struct Cells(Vec<([i32; 3], u16)>, Allowed);

impl<O: Orient> RayQuery<O> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        ray_query::nearest_cell_by(&self.0, ray, tmax, &self.1)
    }
}

/// How corner cases are decided, and whether its query's hits hold the orientation.
struct Node(Allowed, bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let h: &heightfield::Value = io.input(0);
        let cells = heightfield::cells(&**h);
        ray_query::put(io, 0, self.1, Cells(cells, self.0.clone()));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest box of every column's cells along the ray.",
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query")],
        knobs: Rules::knobs(),
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(Allowed::of(k), k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: Rules::cases(),
    }
}
