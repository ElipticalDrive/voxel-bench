//! A generator of textures for the checks of components: each frame the textures of `count`
//! materials' faces, each face showing one of `pictures` random pictures or none (faces may
//! share one), each picture 1 to 4 texels wide and high, each texel's component from 0 to 1
//! drawn as [`crate::random`] says (every bit random; now and then exactly 0 or 1); the datum
//! [`pictures::TRANSMISSION`] mapped the same way, from the same pictures. Each face's corners
//! are a square lying one of the eight ways, each as likely, of a size and at a place drawn (now
//! and then the unit square's). The pictures are packed into one map as [`Textures::packed_with`] does. `seed` chooses them; each frame's
//! textures are new.
use std::sync::Arc;

use crate::edges::the_world::materials::pictures::{self, Face, Picture, SQUARE, Textures, turned};
use crate::random::{self, hash, number};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

/// The most texels a picture is wide or high.
const WIDEST: u32 = 4;

struct Node {
    seed: u32,
    count: u32,
    pictures: u32,
    frame: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = random::of_frame(self.seed, self.frame);
        let mut i = 0u32;
        let mut next = || {
            i += 1;
            hash(s ^ i)
        };
        let n = self.pictures;
        // Per face one of the pictures or none, each as likely.
        let faces = |next: &mut dyn FnMut() -> u32| -> Vec<[Option<u32>; 6]> {
            (0..self.count).map(|_| [0; 6].map(|_| (next() % (n + 1)).checked_sub(1))).collect()
        };
        let images = faces(&mut next);
        let through = faces(&mut next);
        let list: Vec<Picture> = (0..n)
            .map(|_| {
                let size = [1 + next() % WIDEST, 1 + next() % WIDEST];
                let texels = (0..size[0] * size[1]).map(|_| [0; 3].map(|_| number(next(), 0.0, 1.0, &[0.0, 1.0]))).collect();
                Picture { size, texels }
            })
            .collect();
        self.frame += 1;
        let mut t = Textures::packed_with(&list, &images, &[(pictures::TRANSMISSION, &through)]);
        for f in t.faces.iter_mut().chain(t.data.iter_mut().flat_map(|d| &mut d.faces)).flatten().flatten() {
            let turn = next() % 8;
            let size = number(next(), 0.05, 2.0, &[1.0]);
            let at = [0; 2].map(|_| number(next(), -1.0, 1.0, &[0.0]));
            *f = Face::of(f.id(), SQUARE.map(|p| turned(turn, p)).map(|c| [0, 1].map(|i| at[i] + size * c[i])));
        }
        io.put::<pictures::Value>(0, Arc::new(t));
    }
}

pub type Is<'s> = crate::nodes::pictures_source::PicturesSource<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    Component {
        outputs: vec![crate::edges::the_world::port("pictures").gives("materials.pictures")],
        knobs: vec![
            whole("seed", 1.0, "which textures"),
            whole("count", 8.0, "materials given textures"),
            whole("pictures", 4.0, "pictures the faces choose from (0: none)"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("pictures", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random textures of the materials' faces, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| {
                let count = |name| k.get(name).max(0.0) as u32;
                Box::new(Node { seed: k.get("seed") as u32, count: count("count"), pictures: count("pictures"), frame: 0 })
            }),
        )
    }
}
