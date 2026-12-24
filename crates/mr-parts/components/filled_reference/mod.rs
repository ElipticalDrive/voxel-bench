//! The reference of a view's hits given with half of them cast: the ideal, the hits cast at
//! every pixel. Its input holds them, so it gives each pixel its hit of the input, those of the
//! pixels of odd x + y too, which only a reference may read: a technique takes them as not cast.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data, field,
    ray_query::{self, Held, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The parts its output's hits hold.
struct Node(u32);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: laid::Value = io.input::<laid::Value>(0).clone();
        let (w, held) = (io.extent[0], Held::new(self.0));
        let kept = |[x, y]: [u32; 2]| hits.get((y * w + x) as usize).kept_in(held);
        let out = laid::HitField::from_fn(held, io.extent, io.rows, kept);
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("filled").carries("hits")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("filled", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the hit cast at each pixel, those a technique takes as not cast too.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
