//! The world's exposed faces by bit masks (the first half of binary greedy meshing: cgerikj's
//! "binary-greedy-meshing" 2023, after Lysenko's "Meshing in a Minecraft game", 2012): keeps the
//! cells the world changes set, and per axis holds each line of cells (the other two coordinates
//! fixed) as 64-bit words of occupancy, chunk k holding the coordinates 64k .. 64k + 63 along
//! the line (floor division, so negatives work). The faces facing + along the line of a chunk
//! `m` are `m & !((m >> 1) | next << 63)`, facing - `m & !((m << 1) | previous)` (`next`'s and
//! `previous`'s bits those of the neighbouring chunks' first and last cell; an absent chunk is
//! 0), each set bit a face of its cell with its material. Every frame afresh, in order by
//! (z, y, x) of the cell, then the normal.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Default)]
struct Node {
    /// Solid cells and their materials.
    cells: BTreeMap<[i32; 3], u16>,
}

/// The faces of `cells`, sorted by [`faces::tie_key`].
pub fn find(cells: &BTreeMap<[i32; 3], u16>) -> Vec<Face> {
    let mut out = vec![];
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        // Occupancy per line (its other two coordinates) and chunk.
        let mut lines: HashMap<([i32; 2], i32), u64> = HashMap::new();
        for cell in cells.keys() {
            let bit = cell[a].rem_euclid(64) as u32;
            *lines.entry(([cell[b], cell[c]], cell[a].div_euclid(64))).or_default() |= 1 << bit;
        }
        for (&(other, k), &m) in &lines {
            let next = lines.get(&(other, k + 1)).map_or(0, |n| n & 1);
            let previous = lines.get(&(other, k - 1)).map_or(0, |p| p >> 63);
            for (sign, mut bits) in [(1i8, m & !((m >> 1) | next << 63)), (-1, m & !((m << 1) | previous))] {
                while bits != 0 {
                    let mut cell = [0; 3];
                    (cell[a], cell[b], cell[c]) = (k * 64 + bits.trailing_zeros() as i32, other[0], other[1]);
                    bits &= bits - 1;
                    let mut normal = [0; 3];
                    normal[a] = sign;
                    out.push(Face { cell, normal, material: cells[&cell] });
                }
            }
        }
    }
    out.sort_by_key(faces::tie_key);
    out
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
        io.put::<faces::Value>(0, Arc::new(find(&self.cells)));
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
            "Every side of a solid cell facing an empty one, found by bit masks of the cells' lines.",
            mr_core::node_maker(|_| Box::new(Node::default())),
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

    /// Over random worlds crossing chunk borders and zero, the faces are those of every side of
    /// every solid cell whose neighbour is empty.
    #[test]
    fn the_masks_find_every_exposed_side() {
        let mut s = 9u64;
        for round in 0..200 {
            let mut cells = BTreeMap::new();
            let fill = 1 + next(&mut s) % 4;
            for _ in 0..next(&mut s) % 1500 {
                let r = |s: &mut u64, lo: i32, n: u32| lo + (next(s) % n) as i32;
                let c = [r(&mut s, -70, 140), r(&mut s, -3, 7), r(&mut s, -3, 7)];
                if !next(&mut s).is_multiple_of(fill) {
                    cells.insert(c, 1 + r(&mut s, 0, 3) as u16);
                }
            }
            let mut want = vec![];
            for (&cell, &material) in &cells {
                for a in 0..3 {
                    for sign in [1i8, -1] {
                        let mut n = cell;
                        n[a] += sign as i32;
                        if !cells.contains_key(&n) {
                            let mut normal = [0; 3];
                            normal[a] = sign;
                            want.push(Face { cell, normal, material });
                        }
                    }
                }
            }
            want.sort_by_key(faces::tie_key);
            assert_eq!(find(&cells), want, "round {round}");
        }
    }

    /// One cell has six faces; cells at 63 and 64, and at -1 and 0, have none between them.
    #[test]
    fn one_cell_has_six_faces_and_chunk_borders_hide_none() {
        let one: BTreeMap<_, _> = [([0, 0, 0], 1)].into();
        assert_eq!(find(&one).len(), 6);
        for (lo, hi) in [(63, 64), (-1, 0)] {
            let pair: BTreeMap<_, _> = [([lo, 0, 0], 1), ([hi, 0, 0], 1)].into();
            let got = find(&pair);
            assert_eq!(got.len(), 10);
            assert!(got.iter().all(|f| !(f.normal == [1, 0, 0] && f.cell[0] == lo) && !(f.normal == [-1, 0, 0] && f.cell[0] == hi)));
        }
    }
}
