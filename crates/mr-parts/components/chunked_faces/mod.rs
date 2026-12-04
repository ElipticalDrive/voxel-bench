//! The world's exposed faces by chunk (the block-world engines' meshing: Persson 2009, Lysenko
//! 2012): the world cut into chunks of 16^3 cells, each chunk's faces kept as its own list; a
//! change re-meshes only the chunks it can touch (its own and those of its six neighbours). The
//! faces are the chunks' lists in chunk order, the same set as every side of a solid cell
//! facing an empty one.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Knobs, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// A chunk's edge, in cells.
const CHUNK: i32 = 16;

/// The chunk a cell lies in.
fn chunk(cell: [i32; 3]) -> [i32; 3] {
    cell.map(|c| c.div_euclid(CHUNK))
}

#[derive(Default)]
struct Node {
    /// Solid cells and their materials; ordered, so the faces come in the same order each run.
    cells: BTreeMap<[i32; 3], u16>,
    /// Each chunk's exposed faces (the chunks that have any), in order by chunk.
    lists: BTreeMap<[i32; 3], Vec<Face>>,
    faces: faces::Value,
}

fn step(cell: [i32; 3], side: usize) -> [i32; 3] {
    [0, 1, 2].map(|a| cell[a] + SIDES[side][a] as i32)
}

impl Node {
    /// Makes the list of `chunk` what the cells say: every side of each of its solid cells
    /// whose neighbour is empty; an empty list removes the chunk.
    fn remesh(&mut self, at: [i32; 3]) {
        let lo = at.map(|c| c * CHUNK);
        let hi = lo.map(|c| c + CHUNK - 1);
        let mut list = Vec::new();
        for (&cell, &material) in self.cells.range(lo..=hi) {
            if chunk(cell) != at {
                continue;
            }
            for (side, &normal) in SIDES.iter().enumerate() {
                if !self.cells.contains_key(&step(cell, side)) {
                    list.push(Face { cell, normal, material });
                }
            }
        }
        if list.is_empty() {
            self.lists.remove(&at);
        } else {
            self.lists.insert(at, list);
        }
    }
    /// The lists of the chunks a change can touch made what the cells say.
    fn update(&mut self, changed: impl Iterator<Item = [i32; 3]>) {
        let mut dirty = BTreeSet::new();
        for c in changed {
            dirty.insert(chunk(c));
            for side in 0..SIDES.len() {
                dirty.insert(chunk(step(c, side)));
            }
        }
        for d in dirty {
            self.remesh(d);
        }
        self.faces = Arc::new(self.lists.values().flatten().copied().collect());
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &world_changes::Value = io.input(0);
        for c in changes.iter() {
            match c.material {
                0 => self.cells.remove(&c.cell),
                m => self.cells.insert(c.cell, m),
            };
        }
        if !changes.is_empty() {
            self.update(changes.iter().map(|c| c.cell));
        }
        io.put::<faces::Value>(0, self.faces.clone());
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![faces::port("faces")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("faces", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Every side of a solid cell facing an empty one, kept as a list per 16^3 chunk and re-meshed only where a change reaches.",
            mr_core::node_maker(|_: &Knobs| Box::new(Node::default())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    #[test]
    fn chunks_of_cells() {
        assert_eq!(chunk([-1, 0, 15]), [-1, 0, 0]);
        assert_eq!(chunk([16, 0, 0]), [1, 0, 0]);
        let mut n = Node::default();
        n.cells.insert([0, 0, 0], 1);
        n.update(std::iter::once([0, 0, 0]));
        assert_eq!(n.faces.len(), 6);
    }

    /// After random rounds of changes the faces, as a sorted set, are every side of every
    /// solid cell facing an empty one.
    #[test]
    fn chunked_lists_hold_every_exposed_side() {
        let mut s = 3u64;
        for round in 0..60 {
            let mut r = |m: u32| next(&mut s) % m;
            let mut n = Node::default();
            let span = 2 + r(40);
            for _ in 0..12 {
                let mut batch = BTreeMap::new();
                for _ in 0..r(30) {
                    let c = [0, 1, 2].map(|a| r(span) as i32 - if a == 1 { 1 } else { span as i32 / 2 });
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(4) as u16 });
                }
                for (&c, &m) in &batch {
                    if m == 0 { n.cells.remove(&c) } else { n.cells.insert(c, m) };
                }
                n.update(batch.keys().copied());
                let mut got: Vec<_> = n.faces.iter().map(|f| (f.cell, f.normal, f.material)).collect();
                got.sort();
                let mut want = Vec::new();
                for (&c, &m) in &n.cells {
                    for (side, &normal) in SIDES.iter().enumerate() {
                        if !n.cells.contains_key(&step(c, side)) {
                            want.push((c, normal, m));
                        }
                    }
                }
                want.sort();
                assert_eq!(got, want, "round {round}");
            }
        }
    }
}
