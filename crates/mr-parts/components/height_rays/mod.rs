//! The reference of a heightfield seen through a camera: each pixel's camera ray through the
//! shared reference walk over every cell of every column (in (z, y, x) order), up to 1000
//! along it; a miss where nothing is met. The cells are listed once a frame (`list`), as its
//! state, which each pixel reads.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    heightfield::{self, Heightfield},
    ray_query::{self, Hit, Orient},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node {
    /// Whether its hits hold the orientation.
    oriented: bool,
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
pub fn hits<O: Orient, C: Camera + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C) -> Hit<O> {
    ray_query::nearest_cell(&node.cells, &cam.ray(px, extent), 1000.0).unwrap_or(Hit::MISS)
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C) -> Hit<O>;
    list);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let h: heightfield::Value = io.input::<heightfield::Value>(1).clone();
            list(self, &*h);
        } else if self.oriented {
            self.run::<ray_query::Orientation>(io)
        } else {
            self.run::<()>(io)
        }
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest column cell along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), heightfield::port("heightfield"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "list",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar"],
        }, FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::State, Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { oriented: k.output_holds(0, ray_query::ORIENTATION), cells: vec![] })),
        code: vec![("scalar", ray_query::holdings_code!("hits, list", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
