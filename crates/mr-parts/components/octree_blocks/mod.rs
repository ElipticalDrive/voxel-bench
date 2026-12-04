//! A world's solid cells cut into the largest aligned cubes of one material (the region octree
//! of Meagher 1982, Samet 1984): the root is the smallest cube of 2^L cells a side from the
//! lowest cell holding them all; a cube wholly of one material is one block, a wholly empty
//! cube nothing, any other cube is split into its eight octants (in order of digit: z, y, x
//! bits); a cube of one cell is always a block. Every frame afresh from the cells kept.
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so the
//! offsets from the lowest cell stay below 2^30.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

/// The blocks of `cells` (offsets from the lowest cell, with their materials) inside the cube of
/// 2^`level` cells a side at `origin` (offsets): wholly one material and full, one block; empty,
/// none; otherwise those of its eight octants, in order of digit (z, y, x bits).
fn cube(cells: &[([u32; 3], u16)], origin: [u32; 3], level: u32, low: [i32; 3], out: &mut Vec<Block>) {
    let Some(&(_, m)) = cells.first() else { return };
    let full = cells.len() as u128 == 1u128 << (3 * level);
    if level == 0 || (full && cells.iter().all(|c| c.1 == m)) {
        let side = 1u32 << level;
        out.push(Block { cell: [0, 1, 2].map(|a| low[a] + origin[a] as i32), extent: [side; 3], material: m });
        return;
    }
    let half = 1u32 << (level - 1);
    let digit = |c: &([u32; 3], u16)| (0..3).fold(0, |d, a| d | ((((c.0[a] - origin[a]) >> (level - 1)) & 1) as usize) << a);
    let mut parts: [Vec<([u32; 3], u16)>; 8] = Default::default();
    for c in cells {
        parts[digit(c)].push(*c);
    }
    for (d, part) in parts.iter().enumerate() {
        let o = [0, 1, 2].map(|a| origin[a] + half * ((d >> a) & 1) as u32);
        cube(part, o, level - 1, low, out);
    }
}

/// The blocks cutting `cells`: the largest aligned cubes of one material.
pub fn merge(cells: &BTreeMap<[i32; 3], u16>) -> Vec<Block> {
    let mut out = vec![];
    if cells.is_empty() {
        return out;
    }
    let low = [0, 1, 2].map(|a| cells.keys().map(|c| c[a]).min().unwrap());
    let offsets: Vec<([u32; 3], u16)> =
        cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| (c[a] as i64 - low[a] as i64) as u32), m)).collect();
    let span = offsets.iter().flat_map(|c| c.0).max().unwrap_or(0);
    let level = 32 - span.leading_zeros();
    cube(&offsets, [0; 3], level, low, &mut out);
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
        io.put::<blocks::Value>(0, Arc::new(merge(&self.0)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_29, &[])],
        outputs: vec![blocks::port("blocks")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("boxes", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "The solid cells cut into the largest aligned cubes of one material (a region octree).",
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

    /// Over random worlds the blocks cover exactly the cells, each once, none mixing materials.
    #[test]
    fn the_blocks_cover_exactly_the_cells() {
        let mut s = 5u64;
        for round in 0..300 {
            let mut cells = BTreeMap::new();
            let (span, mats) = (1 + next(&mut s) % 9, 1 + next(&mut s) % 3);
            for _ in 0..next(&mut s) % 400 {
                let r = |s: &mut u64| (next(s) % span) as i32 - 4;
                cells.insert([r(&mut s), r(&mut s), r(&mut s)], 1 + (next(&mut s) % mats) as u16);
            }
            let mut want: Vec<_> = cells.iter().map(|(&c, &m)| (c, m)).collect();
            want.sort_by_key(|c| [c.0[2], c.0[1], c.0[0]]);
            let got = merge(&cells);
            let mut cover = blocks::covered(&got);
            cover.sort_by_key(|c| [c.0[2], c.0[1], c.0[0]]);
            assert_eq!(cover, want, "round {round}");
            assert!(got.iter().all(|b| b.material != 0 && b.extent.iter().all(|&e| e > 0)));
        }
    }

    /// A solid aligned 4 x 4 x 4 cube is one block; the 2 x 2 x 2 cube from [1,1,1] beside a cell at
    /// the origin is eight blocks of one cell; cells across zero are held.
    #[test]
    fn solid_cubes_are_one_block() {
        let solid = |lo: i32, n: i32| -> BTreeMap<[i32; 3], u16> {
            (0..n * n * n).map(|i| ([lo + i % n, lo + i / n % n, lo + i / (n * n)], 1)).collect()
        };
        assert_eq!(merge(&solid(0, 4)), [Block { cell: [0, 0, 0], extent: [4, 4, 4], material: 1 }]);
        // Aligned from the lowest cell: alone the 2 x 2 x 2 from [1,1,1] is one block; with a
        // cell at the origin the cube is off the grid, so eight blocks of one cell.
        assert_eq!(merge(&solid(1, 2)).len(), 1);
        let mut off = solid(1, 2);
        off.insert([0, 0, 0], 2);
        assert_eq!(merge(&off).len(), 9);
        let across: BTreeMap<_, _> = [([-1, 0, 0], 1), ([0, 0, 0], 1)].into();
        assert_eq!(merge(&across), [Block { cell: [-1, 0, 0], extent: [1, 1, 1], material: 1 }, Block { cell: [0, 0, 0], extent: [1, 1, 1], material: 1 }]);
    }
}
