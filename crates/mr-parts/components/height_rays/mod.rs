//! The reference of a heightfield seen through a camera: each pixel's camera ray through the
//! shared reference walk over every cell of every column (in (z, y, x) order), up to 1000
//! along it; a miss where nothing is met.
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

/// Whether its hits hold the orientation.
pub struct Node(bool);

/// The nearest of the heightfield's cells along pixel `px`'s ray, for scalar code built
/// together (camera and heightfield compiled in where the build gives them as their providers'
/// own values). Its node's own `call` lists the cells once a frame, not once a pixel.
#[inline]
pub fn hits<O: Orient, C: Camera + ?Sized, H: Heightfield + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    h: &H,
) -> Hit<O> {
    ray_query::nearest_cell(&heightfield::cells(h), &cam.ray(px, extent), 1000.0).unwrap_or(Hit::MISS)
}
ray_query::holdings!(hits<C: Camera, H: Heightfield>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, h: &H) -> Hit<O>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<ray_query::Orientation>(io) } else { run::<()>(io) }
    }
}

fn run<O: Orient>(io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let h: &heightfield::Value = io.input(1);
    let cells = heightfield::cells(&**h);
    let screen = io.extent;
    let out = Field::from_fn(io.extent, io.rows, |px| ray_query::nearest_cell(&cells, &cam.ray(px, screen), 1000.0).unwrap_or(Hit::MISS));
    io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest column cell along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), heightfield::port("heightfield"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits")],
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
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
