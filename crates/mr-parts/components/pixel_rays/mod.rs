//! The reference of primary rays: each pixel's camera ray asked of the query, up to 1000
//! along it; a miss where nothing is met.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// Whether its hits hold the orientation.
pub struct Node(bool);

/// The query's answer along pixel `px`'s ray, for scalar code built together (camera and query
/// compiled in where the build gives them as their providers' own values) and its node's own
/// `call` alike.
#[inline]
pub fn hits<I: Orient, O: Orient, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
) -> Hit<O> {
    query.cast(&cam.ray(px, extent), 1000.0).map_or(Hit::MISS, Hit::to)
}
ray_query::holdings!(hits<C: Camera, Q: RayQuery<I>>(
    node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C, query: &Q) -> Hit<O>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<Orientation>(self, io) } else { run::<()>(self, io) }
    }
}

fn run<O: Orient>(node: &Node, io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input::<O>(io, 1);
    let screen = io.extent;
    let hit = |px| hits::<O, O, _, _>(node, px, screen, &**cam, &*query);
    let out = Field::from_fn(io.extent, io.rows, hit);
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
        new: mr_core::node_maker(|k| Box::new(Node(k.output_holds(0, ray_query::ORIENTATION)))),
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
