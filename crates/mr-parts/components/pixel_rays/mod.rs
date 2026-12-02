//! The reference of primary rays: each pixel's camera ray asked of the query, up to 1000
//! along it; a miss where nothing is met.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera,
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// Whether its hits hold the orientation.
struct Node(bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<Orientation>(io) } else { run::<()>(io) }
    }
}

fn run<O: Orient>(io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input::<O>(io, 1);
    let screen = io.extent;
    let out = Field::from_fn(io.extent, io.rows, |px| query.cast(&cam.ray(px, screen), 1000.0).unwrap_or(Hit::MISS));
    io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the query's answer along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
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
