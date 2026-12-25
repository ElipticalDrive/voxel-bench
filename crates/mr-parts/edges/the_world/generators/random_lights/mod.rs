//! A generator of lights and sky for the checks of components: each frame a random sky colour
//! and six random side lights, each number from 0 to 1 drawn as [`crate::random`] says (every
//! bit random; now and then exactly 0 or 1). `seed` chooses them.
use crate::edges::the_world::lighting::sky::Lights;
use crate::random::{self, hash, number};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    seed: u32,
    frame: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = random::of_frame(self.seed, self.frame);
        let r = |i: u32| number(hash(s ^ i), 0.0, 1.0, &[0.0, 1.0]);
        self.frame += 1;
        io.put::<Lights>(0, Lights { sky: [0, 1, 2].map(r), sides: [3, 4, 5, 6, 7, 8].map(r) });
    }
}

pub type Is<'s> = crate::nodes::lights_source::LightsSource<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![crate::edges::the_world::port("sky").gives("lighting.sky")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which lights", step: 1.0, ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random lights and sky, a new one each frame, for the checks of components.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, frame: 0 })),
        )
    }
}
