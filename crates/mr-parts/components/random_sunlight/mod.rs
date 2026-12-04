//! A generator of sunlight for the checks of components: each frame a random direction in the
//! upper half of space (+y up: y from 1/16 to 1, x and z from -1 to 1, the vector then scaled to
//! length 1) and a random strength per colour component from 0 to 1, each number drawn as
//! [`crate::random`] says (now and then exactly 0 or 1 for the strength). `seed` chooses them.
use crate::edges::sunlight::{self, Sunlight};
use crate::random::{hash, number};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    seed: u32,
    frame: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9));
        let r = |i: u32, lo: f32, specials: &[f32]| number(hash(s ^ i), lo, 1.0, specials);
        self.frame += 1;
        let d = [r(0, -1.0, &[]), r(1, 1.0 / 16.0, &[]), r(2, -1.0, &[])];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let toward = d.map(|c| c / len);
        io.put::<Sunlight>(0, Sunlight { toward, strength: [3, 4, 5].map(|i| r(i, 0.0, &[0.0, 1.0])) });
    }
}

pub fn component() -> Component {
    Component {
        outputs: vec![sunlight::port("sun")],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which sunlight", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("sun", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random sunlight, a new one each frame, for the checks of components: a direction in the upper half of space, a strength from 0 to 1.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, frame: 0 })),
        )
    }
}
