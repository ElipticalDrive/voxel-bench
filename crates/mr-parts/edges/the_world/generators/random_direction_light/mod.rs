//! A generator of lights for the checks of components: each frame one direction light of
//! angular size 0, toward a random direction in the
//! upper half of space (+y up: y from 1/16 to 1, x and z from -1 to 1, the vector then scaled to
//! length 1) and a random strength per colour component from 0 to 1, each number drawn as
//! [`crate::random`] says (now and then exactly 0 or 1 for the strength). `seed` chooses them.
use std::sync::Arc;

use crate::edges::the_world::lighting::lights::{self, Light};
use crate::random::{self, hash, number};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    seed: u32,
    frame: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = random::of_frame(self.seed, self.frame);
        let r = |i: u32, lo: f32, specials: &[f32]| number(hash(s ^ i), lo, 1.0, specials);
        self.frame += 1;
        let d = [r(0, -1.0, &[]), r(1, 1.0 / 16.0, &[]), r(2, -1.0, &[])];
        let light = Light::direction(lights::unit(d), [3, 4, 5].map(|i| r(i, 0.0, &[0.0, 1.0])), 0.0);
        io.put::<lights::Value>(0, Arc::new(vec![light]));
    }
}

pub type Is<'s> = crate::nodes::light_list_source::LightListSource<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![crate::edges::the_world::port("lights").gives("lighting.lights")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which light", step: 1.0, ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "A random direction light, a new one each frame, for the checks of components: a direction in the upper half of space, a strength from 0 to 1.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, frame: 0 })),
        )
    }
}
