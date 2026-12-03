//! A generator of material colours for the checks of components: each frame a list of `count`
//! random colours, each component on a grid of 1/256 from 0 to 1. `seed` chooses them; each
//! frame's list is new.
use std::sync::Arc;

use crate::edges::materials::{self, Material};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    seed: u32,
    count: u32,
    frame: u32,
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9));
        let r = |i: u32| (hash(s ^ i) % 257) as f32 / 256.0;
        let list = (0..self.count).map(|k| Material { colour: [0, 1, 2].map(|c| r(3 * k + c)) }).collect();
        self.frame += 1;
        io.put::<materials::Value>(0, Arc::new(list));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Random material colours, for the checks of components.",
        inputs: vec![],
        outputs: vec![materials::port("materials")],
        knobs: vec![knob("seed", 1.0, "which colours"), knob("count", 8.0, "materials coloured")],
        functions: vec![FnDecl {
            name: "materials",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k: &Knobs| Box::new(Node { seed: k.get("seed") as u32, count: k.get("count").max(0.0) as u32, frame: 0 })),
        code: vec![],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
