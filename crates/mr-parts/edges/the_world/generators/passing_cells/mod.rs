//! A generator of world changes for the checks of components: a world held in part, its parts
//! arriving and leaving. The world is one for a `seed` and never changes: about half of its
//! cells are set, each to a material of its own (now and then the largest, 65535). Held of it is
//! a cube of `size` cells a side that moves on: the first frame gives, around the origin, what
//! stands in the place of cells not there yet, every cell of the cube of one material; the
//! second replaces it, those still held given as the world has them, `step` cells further along each axis (either way, by the seed); the
//! third, `far` cells further still; the fourth, back where it was before; the fifth finds it
//! there, no cell changed, and the next three go on so from there. Each frame gives the cells
//! arriving, and those leaving set to 0; a cell of both cubes is given again only where it
//! changes. So a storage forgetting to let a part go, or to replace a stand-in, shows it still
//! around the origin, where the probes ask.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::the_world::geometry::{self, Change};
use crate::random::{hash, hash3};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

/// The material of every cell standing in for the first part: none the world's cells have.
const STAND_IN: u16 = 8;

/// The cells held, with their materials.
type Held = BTreeMap<[i32; 3], u16>;

struct Node {
    seed: u32,
    size: i32,
    step: i32,
    far: i32,
    frame: i32,
    held: Held,
}

impl Node {
    /// The material of `cell` in the world (0: empty).
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = hash3(self.seed, cell[0], cell[1], cell[2]);
        match r & 1 {
            0 => 0,
            _ if (r >> 1).is_multiple_of(16) => u16::MAX,
            _ => 1 + (r >> 5) as u16 % 7,
        }
    }

    /// The cells held at `frame`.
    fn at(&self, frame: i32) -> Held {
        // Of each four frames: where the last one stood, a step on, far away, back.
        let steps = frame / 4 + i32::from(frame % 4 != 0);
        let along = steps * self.step + if frame % 4 == 2 { self.far } else { 0 };
        let ways = hash(self.seed);
        let lo = [0, 1, 2].map(|a| -self.size / 2 + if ways >> a & 1 == 0 { along } else { -along });
        let s = self.size;
        let cells = (0..s * s * s).map(|k| [lo[0] + k % s, lo[1] + k / s % s, lo[2] + k / s / s]);
        let material = |c| if frame == 0 { STAND_IN } else { self.material(c) };
        cells.map(|c| (c, material(c))).filter(|c| c.1 != 0).collect()
    }
}

/// What makes `from` into `to`: the cells leaving set to 0, then those arriving or replaced.
fn between(from: &Held, to: &Held) -> Vec<Change> {
    let gone = from.keys().filter(|c| !to.contains_key(*c)).map(|&cell| Change { cell, material: 0 });
    let come = to.iter().filter(|(c, m)| from.get(*c) != Some(m)).map(|(&cell, &material)| Change { cell, material });
    gone.chain(come).collect()
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let next = self.at(self.frame);
        let changes = between(&self.held, &next);
        self.held = next;
        self.frame += 1;
        io.put::<geometry::Value>(0, Arc::new(changes));
    }
}

pub type Is<'s> = crate::nodes::changes_source::ChangesSource<'s>;

/// The knobs' defaults, at which the cells of a check's frames lie near the origin.
const NEAR: &[(&str, f64)] = &[("size", 8.0), ("step", 3.0), ("far", 100.0)];

pub fn component() -> Component {
    let docs = ["the cube held, cells a side", "cells it moves on along each axis", "cells it goes away along each axis"];
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    let sizes = NEAR.iter().zip(docs).map(|(&(name, default), doc)| knob(name, default, doc));
    Component {
        outputs: vec![
            crate::edges::the_world::port("changes").gives("geometry")
                .within(geometry::NEAR_2_20, NEAR)
                .within(geometry::NEAR_2_29, NEAR),
        ],
        knobs: std::iter::once(knob("seed", 1.0, "which world, and which way the cube moves")).chain(sizes).collect(),
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("changes", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "A world held in part, its parts arriving and leaving, for the checks of components.",
            mr_core::node_maker(|k: &Knobs| {
                let whole = |name| k.get(name) as i32;
                let (size, step, far) = (whole("size").max(1), whole("step"), whole("far"));
                Box::new(Node { seed: k.get("seed") as u32, size, step, far, frame: 0, held: Held::new() })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Known answers: the cubes of the first six frames by where they lie, each value taking
    /// what was held to what is, no cell given twice, and some cells staying as it steps on, those
    /// of the first cube replaced: a stand-in, each cell full.
    #[test]
    fn a_cube_steps_on_goes_far_and_comes_back() {
        for seed in 1..4 {
            let node = Node { seed, size: 8, step: 3, far: 100, frame: 0, held: Held::new() };
            let mut held = Held::new();
            for (frame, along) in [0, 3, 103, 3, 3, 6].into_iter().enumerate() {
                let next = node.at(frame as i32);
                assert!(!next.is_empty());
                for a in 0..3 {
                    let lo = -4 + if hash(seed) >> a & 1 == 0 { along } else { -along };
                    assert!(next.keys().all(|c| (lo..lo + 8).contains(&c[a])), "seed {seed}, frame {frame}, axis {a}");
                }
                let changes = between(&held, &next);
                assert_eq!(geometry::breaches(&changes), vec![0; changes.len()]);
                let stay = held.keys().filter(|c| next.contains_key(*c)).count();
                let replaced = held.iter().filter(|(c, m)| next.get(*c).is_some_and(|n| n != *m)).count();
                assert_eq!(replaced, if frame == 1 { stay } else { 0 });
                assert_eq!(next.len() == 512 && next.values().all(|&m| m == STAND_IN), frame == 0);
                assert_eq!(changes.len(), held.len() + next.len() - 2 * stay + replaced);
                assert_eq!(stay > 0, [false, true, false, false, true, true][frame], "seed {seed}, frame {frame}");
                geometry::Cells::apply(&mut held, &changes);
                assert_eq!(held, next);
            }
        }
    }
}
