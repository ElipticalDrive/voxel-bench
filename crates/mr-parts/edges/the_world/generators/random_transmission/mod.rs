//! A generator of the share of light materials let through, for the checks of components: each
//! frame a list of `count` random numbers from 0 to 1 drawn as [`crate::random`] says (every bit
//! random; now and then exactly 0 or 1). `seed` chooses them; each frame's list is new.
use std::sync::Arc;

use crate::edges::the_world::materials::transmission::{self, Transmission};
use crate::random::{self, hash, number};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    seed: u32,
    count: u32,
    frame: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = random::of_frame(self.seed, self.frame);
        let list = (0..self.count).map(|k| Transmission { share: number(hash(s ^ k), 0.0, 1.0, &[0.0, 1.0]) }).collect();
        self.frame += 1;
        io.put::<transmission::Value>(0, Arc::new(list));
    }
}

pub type Is<'s> = crate::nodes::transmission_source::TransmissionSource<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    Component {
        outputs: vec![crate::edges::the_world::port("transmission").gives("materials.transmission")],
        knobs: vec![whole("seed", 1.0, "which numbers"), whole("count", 8.0, "materials given one")],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("transmission", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random shares of light the materials let through, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| Box::new(Node { seed: k.get("seed") as u32, count: k.get("count") as u32, frame: 0 })),
        )
    }
}
