//! A generator of lights and sky for the checks of components: each frame a random sky colour
//! and six random side lights, each number on a grid of 1/256 from 0 to 1. `seed` chooses them.
use crate::edges::lights::{self, Lights};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    seed: u32,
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
        self.frame += 1;
        io.put::<Lights>(0, Lights { sky: [0, 1, 2].map(r), sides: [3, 4, 5, 6, 7, 8].map(r) });
    }
}

pub fn component() -> Component {
    Component {
        doc: "Random lights and sky, a new one each frame, for the checks of components.",
        inputs: vec![],
        outputs: vec![lights::port("lights")],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which lights", modes: &[] }],
        functions: vec![FnDecl {
            name: "lights",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, frame: 0 })),
        code: vec![],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
