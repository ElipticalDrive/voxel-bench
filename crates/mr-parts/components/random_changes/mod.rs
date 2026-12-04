//! A generator of world changes for the checks of components. Its first frame: a random world,
//! about a quarter of the cells of a box `size` cells a side around the origin set to random
//! materials (now and then the largest, 65535). Each frame after: `edits` changes at random
//! cells of the box grown by two cells each side (so storages must grow), about half of them
//! clearing the cell, each cell at most once; every third frame also clears the world's
//! highest layer along a random axis (so bounds must shrink). `seed` chooses all of it.
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use crate::edges::world_changes::{self, Change};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    seed: u32,
    size: i32,
    edits: u32,
    frame: u32,
    /// The world as emitted so far.
    world: BTreeMap<[i32; 3], u16>,
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

impl Node {
    /// The `i`-th random number of this frame.
    fn random(&self, i: u32) -> u32 {
        hash(hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9)) ^ i)
    }
    fn material(&self, i: u32) -> u16 {
        let r = self.random(i);
        if r.is_multiple_of(16) { u16::MAX } else { 1 + (r >> 4) as u16 % 7 }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (s, lo) = (self.size, -self.size / 2);
        let mut changes = vec![];
        if self.frame == 0 {
            for z in lo..lo + s {
                for y in lo..lo + s {
                    for x in lo..lo + s {
                        let i = (((z - lo) * s + (y - lo)) * s + (x - lo)) as u32;
                        if self.random(2 * i).is_multiple_of(4) {
                            changes.push(Change { cell: [x, y, z], material: self.material(2 * i + 1) });
                        }
                    }
                }
            }
        } else {
            let (lo, side) = (lo - 2, (s + 4) as u32);
            let mut seen = HashSet::new();
            for e in 0..self.edits {
                let r = [0, 1, 2].map(|a| self.random(4 * e + a) % side);
                let cell = r.map(|v| lo + v as i32);
                if seen.insert(cell) {
                    let clear = self.random(4 * e + 3).is_multiple_of(2);
                    changes.push(Change { cell, material: if clear { 0 } else { self.material(4 * e + 3) } });
                }
            }
        }
        if self.frame > 0 && self.frame.is_multiple_of(3) && !self.world.is_empty() {
            let a = (self.random(u32::MAX) % 3) as usize;
            let top = self.world.keys().map(|c| c[a]).max().expect("not empty");
            let edited: HashSet<[i32; 3]> = changes.iter().map(|c| c.cell).collect();
            let layer = self.world.keys().filter(|c| c[a] == top && !edited.contains(*c));
            let cleared: Vec<Change> = layer.map(|&cell| Change { cell, material: 0 }).collect();
            changes.extend(cleared);
        }
        for c in &changes {
            if c.material == 0 {
                self.world.remove(&c.cell);
            } else {
                self.world.insert(c.cell, c.material);
            }
        }
        self.frame += 1;
        io.put::<world_changes::Value>(0, Arc::new(changes));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, ..Default::default() };
    Component {
        // A world of the default size lies near the origin.
        outputs: vec![
            world_changes::port("changes")
                .within(world_changes::NEAR_2_20, &[("size", 16.0)])
                .within(world_changes::NEAR_2_29, &[("size", 16.0)]),
        ],
        knobs: vec![
            knob("seed", 1.0, "which sample"),
            knob("size", 16.0, "the world's box, cells a side, around the origin"),
            knob("edits", 48.0, "changes a frame after the first"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("changes", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Random worlds and random edits, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| {
                Box::new(Node { seed: k.get("seed") as u32, size: (k.get("size") as i32).max(1), edits: k.get("edits").max(0.0) as u32, frame: 0, world: BTreeMap::new() })
            }),
        )
    }
}
