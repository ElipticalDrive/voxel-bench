//! A small fixed world for tests and first images: a floor, pillars, a ball, an overhang. A
//! source: it emits the whole world as changes on its first frame and nothing after.
use std::sync::Arc;

use crate::edges::world_changes::{self, Change};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    size: i32,
    sent: bool,
}

fn world(s: i32) -> Vec<Change> {
    let mut out = vec![];
    let mut set = |x, y, z, material| out.push(Change { cell: [x, y, z], material });
    for x in 0..s {
        for z in 0..s {
            set(x, 0, z, 1 + ((x / 4 + z / 4) % 2) as u16);
        }
    }
    for (px, pz) in [(s / 5, s / 5), (s - s / 5, s / 5), (s / 5, s - s / 5)] {
        for y in 1..s / 2 {
            set(px, y, pz, 3);
            set(px + 1, y, pz, 3);
        }
    }
    let (c, r) = ([s / 2, s / 4 + 1, s / 2], s / 5);
    for x in c[0] - r..=c[0] + r {
        for y in c[1] - r..=c[1] + r {
            for z in c[2] - r..=c[2] + r {
                let d = [x - c[0], y - c[1], z - c[2]];
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r {
                    set(x, y, z, 4);
                }
            }
        }
    }
    for x in s / 5..s - s / 5 {
        for z in s / 5..s / 5 + 2 {
            set(x, s / 2, z, 5);
        }
    }
    out
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes = if self.sent { vec![] } else { world(self.size) };
        self.sent = true;
        io.put::<world_changes::Value>(0, Arc::new(changes));
    }
}

pub fn component() -> Component {
    Component {
        doc: "A floor of size x size cells, three pillars, a ball and an overhang; materials 1-5.",
        inputs: vec![],
        outputs: vec![world_changes::port("changes")],
        knobs: vec![KnobDecl { name: "size", default: 32.0, doc: "edge of the floor, cells (at least 10)" }],
        functions: vec![FnDecl {
            name: "changes",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k: &Knobs| Box::new(Node { size: (k.get("size") as i32).max(10), sent: false }),
        wgsl: None,
    }
}
