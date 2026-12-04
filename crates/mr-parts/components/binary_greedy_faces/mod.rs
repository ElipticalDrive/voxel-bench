//! The exposed faces of a world merged into quads by bit masks: of the faces of one normal,
//! one plane, one material and one 64-wide run of `b` (the plane's first axis; `b` cut at
//! multiples of 64, so no quad crosses one), a row along `b` is a 64-bit word, a bit a face.
//! A row's runs are found by trailing zeros and ones (`tz`, then the ones from there), a quad
//! grows along `c` (the second axis) over the rows whose word holds the whole run, clearing it.
//! Every frame afresh from the cells kept. Covers the same faces as `greedy_faces`, in a cut
//! that may differ (quads end at multiples of 64 along `b`).
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    quads::{self, Quad},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

/// The quads merging the exposed faces of `cells`, by masks.
pub fn merge(cells: &BTreeMap<[i32; 3], u16>) -> Vec<Quad> {
    let mut out = vec![];
    for normal in SIDES {
        let a = normal.iter().position(|&n| n != 0).expect("an axis");
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        // Per (plane, material, block of 64 along b): the rows by c, each a word.
        let mut rows: BTreeMap<(i32, u16, i32), BTreeMap<i32, u64>> = BTreeMap::new();
        for (&cell, &material) in cells {
            let next = [0, 1, 2].map(|k| cell[k] + normal[k] as i32);
            if !cells.contains_key(&next) {
                let word = rows.entry((cell[a], material, cell[b].div_euclid(64))).or_default();
                *word.entry(cell[c]).or_default() |= 1u64 << cell[b].rem_euclid(64);
            }
        }
        for ((p, material, block), mut slice) in rows {
            let ys: Vec<i32> = slice.keys().copied().collect();
            for y in ys {
                while slice[&y] != 0 {
                    let word = slice[&y];
                    let tz = word.trailing_zeros();
                    let run = (word >> tz).trailing_ones();
                    let mask = if run == 64 { u64::MAX } else { ((1u64 << run) - 1) << tz };
                    let mut h = 0;
                    while slice.get(&(y + h)).is_some_and(|w| w & mask == mask) {
                        *slice.get_mut(&(y + h)).expect("tested") &= !mask;
                        h += 1;
                    }
                    let mut cell = [0; 3];
                    (cell[a], cell[b], cell[c]) = (p, block * 64 + tz as i32, y);
                    out.push(Quad { cell, normal, extent: [run, h as u32], material });
                }
            }
        }
    }
    out
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &world_changes::Value = io.input(0);
        for c in changes.iter() {
            if c.material == 0 {
                self.0.remove(&c.cell);
            } else {
                self.0.insert(c.cell, c.material);
            }
        }
        io.put::<quads::Value>(0, Arc::new(merge(&self.0)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![quads::port("quads")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("quads", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "The exposed faces merged into quads by 64-bit masks per row.",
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

    /// Over random worlds (wide ones too, across the 64 blocks, negative cells) the quads cover
    /// exactly the exposed faces, each once.
    #[test]
    fn the_quads_cover_exactly_the_exposed_faces() {
        let mut s = 5u64;
        for round in 0..300 {
            let mut cells = BTreeMap::new();
            let wide = if round % 3 == 0 { 140 } else { 5 };
            for _ in 0..next(&mut s) % 400 {
                let r = |s: &mut u64, m: u32| (next(s) % m) as i32 - (m / 3) as i32;
                cells.insert([r(&mut s, wide), r(&mut s, 4), r(&mut s, 4)], 1 + (next(&mut s) % 2) as u16);
            }
            let mut want = vec![];
            for (&cell, &material) in &cells {
                for normal in SIDES {
                    if !cells.contains_key(&[0, 1, 2].map(|a| cell[a] + normal[a] as i32)) {
                        want.push((cell, normal, material));
                    }
                }
            }
            want.sort_by_key(|f| ([f.0[2], f.0[1], f.0[0]], f.1));
            assert_eq!(quads::covered(&merge(&cells)), want, "round {round}");
        }
    }
}
