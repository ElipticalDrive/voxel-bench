//! A generator of fields of colour for the checks of components: per pixel three random
//! channels on a grid of 1/64 in [0, 4) (exact in every API; some 0, some exactly 1 or 2),
//! over the grid of the camera data's pixels. `seed` chooses them.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

struct Node {
    seed: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (s, w) = (hash(self.seed), io.extent[0]);
        let out = Field::from_fn(io.extent, io.rows, |px| {
            let i = px[1] * w + px[0];
            [0, 1, 2].map(|k| (hash(s ^ (3 * i + k)) % 256) as f32 * (1.0 / 64.0))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Fields of random colours in [0, 4), for the checks.",
        inputs: vec![camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which colours", modes: &[] }],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Grid(Extent { input: 0, shape: camera_data::pixels }),
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32 })),
        code: vec![],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
