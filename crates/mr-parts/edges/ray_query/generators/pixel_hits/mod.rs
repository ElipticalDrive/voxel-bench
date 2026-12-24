//! The reference of primary rays: each pixel's camera ray asked of the query, up to 1000
//! along it; a miss where nothing is met. Its hits give the place on the face themselves, as
//! primary rays' do.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field,
    ray_query::{self, Finds, Held, Hit, Members, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

/// The query's answer along pixel `px`'s ray, for scalar code built together (camera and query
/// compiled in where the build gives them as their providers' own values) and its node's own
/// `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
    (asks, gives): (I, O),
) -> Hit<O> {
    ray_query::cast_placed(query, &cam.ray(px, extent), 1000.0, (asks, gives))
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(
    node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C, query: &Q) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        run(self, io)
    }
}

fn run(node: &Node, io: &mut Io) {
    let held = Held::new(node.0);
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input(io, 1);
    let screen = io.extent;
    let hit = |px| hits(node, px, screen, &**cam, &query, (held, held));
    let out = laid::HitField::from_fn(held, io.extent, io.rows, hit);
    io.put::<laid::Value>(0, Arc::new(out));
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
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

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
