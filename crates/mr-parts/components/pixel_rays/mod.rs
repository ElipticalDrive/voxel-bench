//! The reference of primary rays: each pixel's camera ray asked of the query, up to 1000
//! along it; a miss where nothing is met. Its hits give the place on the face themselves, as
//! primary rays' do.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Set, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

/// The query's answer along pixel `px`'s ray, for scalar code built together (camera and query
/// compiled in where the build gives them as their providers' own values) and its node's own
/// `call` alike.
#[inline]
pub fn hits<I: Set, O: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
) -> Hit<O> {
    ray_query::cast_placed(query, &cam.ray(px, extent), 1000.0)
}
ray_query::holdings!(hits<C: Camera, Q: RayQuery<I>>(
    node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C, query: &Q) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

fn run<O: Set>(node: &Node, io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input::<O>(io, 1);
    let screen = io.extent;
    let hit = |px| hits::<O, O, _, _>(node, px, screen, &**cam, &*query);
    let out = Field::from_fn(io.extent, io.rows, hit);
    io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query").gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the query's answer along each pixel's camera ray.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
