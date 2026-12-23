//! The reference of a heightfield seen through a camera: each pixel's camera ray through the
//! shared reference walk over every cell of every column (in (z, y, x) order), up to 1000
//! along it; a miss where nothing is met. The cells are listed once a frame (`list`), as its
//! state, which each pixel reads.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field,
    heightfield::{self, Heightfield},
    ray_query::{self, Held, Hit, Members, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node {
    /// The parts its hits hold.
    held: u32,
    /// The heightfield's cells (`list`).
    cells: Vec<ray_query::Cell>,
}

/// The heightfield's cells, listed as its state from the heightfield alone; for scalar code built
/// together (the heightfield compiled in where the build gives it as its provider's own value)
/// and its node's own `call` alike.
#[inline]
pub fn list<H: Heightfield + ?Sized>(node: &mut Node, h: &H) {
    node.cells = heightfield::cells(h);
}

/// The nearest of the heightfield's cells (its state) along pixel `px`'s ray, for scalar code
/// built together (the camera compiled in where the build gives it as its provider's own value)
/// and its node's own `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C, (_, gives): (I, O)) -> Hit<O> {
    let ray = cam.ray(px, extent);
    ray_query::nearest_cell(&node.cells, &ray, 1000.0, gives).map_or(Hit::miss(gives), |h| h.placed(&ray))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let h: heightfield::Value = io.input::<heightfield::Value>(1).clone();
            list(self, &*h);
        } else {
            Node::run(self, io)
        }
    }
}

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let cam: &camera::Value = io.input(0);
        let screen = io.extent;
        let out = laid::HitField::from_fn(held, io.extent, io.rows, |px| {
            hits(self, px, screen, &**cam, (held, held))
        });
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), heightfield::port("heightfield"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("list", Domain::Once)
        }, FnDecl {
            reads: vec![Read::State, Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", ["list"], "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the nearest column cell along each pixel's camera ray.",
            mr_core::node_maker(|k| Box::new(Node { held: ray_query::held_out(k, 0), cells: vec![] })),
        )
    }
}
