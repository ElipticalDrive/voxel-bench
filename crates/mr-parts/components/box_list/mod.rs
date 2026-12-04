//! A world's solid cells merged greedily into boxes: in the order of the cells by (z, y, x), the
//! first cell not yet taken starts a box, which grows along x as far as cells of its material
//! follow, then along y as long as the whole row above is of it too, then along z as long as
//! the whole layer is. A box of one cell is a box. Every frame afresh from the cells kept.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

/// The blocks merging `cells`.
pub fn merge(cells: &BTreeMap<[i32; 3], u16>) -> Vec<Block> {
    // The cells by (z, y, x).
    let mut left: BTreeMap<[i32; 3], u16> = cells.iter().map(|(c, &m)| ([c[2], c[1], c[0]], m)).collect();
    let mut out = vec![];
    while let Some((&[z, y, x], &m)) = left.iter().next() {
        let mut w = 1;
        while left.get(&[z, y, x + w]) == Some(&m) {
            w += 1;
        }
        let mut h = 1;
        while (0..w).all(|i| left.get(&[z, y + h, x + i]) == Some(&m)) {
            h += 1;
        }
        let mut d = 1;
        while (0..h).all(|j| (0..w).all(|i| left.get(&[z + d, y + j, x + i]) == Some(&m))) {
            d += 1;
        }
        for k in 0..d {
            for j in 0..h {
                for i in 0..w {
                    left.remove(&[z + k, y + j, x + i]);
                }
            }
        }
        out.push(Block { cell: [x, y, z], extent: [w as u32, h as u32, d as u32], material: m });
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
        io.put::<blocks::Value>(0, Arc::new(merge(&self.0)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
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
            "The solid cells merged greedily into boxes of one material.",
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

    /// Over random worlds the boxes cover exactly the cells, each once, none mixing materials.
    #[test]
    fn the_boxes_cover_exactly_the_cells() {
        let mut s = 5u64;
        for round in 0..300 {
            let mut cells = BTreeMap::new();
            for _ in 0..next(&mut s) % 80 {
                let r = |s: &mut u64, m: u32| (next(s) % m) as i32 - 1;
                cells.insert([r(&mut s, 5), r(&mut s, 5), r(&mut s, 5)], 1 + (next(&mut s) % 2) as u16);
            }
            let mut want: Vec<_> = cells.iter().map(|(&c, &m)| (c, m)).collect();
            want.sort_by_key(|c| [c.0[2], c.0[1], c.0[0]]);
            let got = merge(&cells);
            assert_eq!(blocks::covered(&got), want, "round {round}");
            assert!(got.len() <= want.len());
        }
    }

    /// A solid 2 x 2 x 2 of one material is one box; a different material in a corner splits it.
    #[test]
    fn a_solid_block_is_one_box() {
        let mut cells = BTreeMap::new();
        for z in 0..2 {
            for y in 0..2 {
                for x in 0..2 {
                    cells.insert([x, y, z], 1);
                }
            }
        }
        assert_eq!(merge(&cells), [Block { cell: [0, 0, 0], extent: [2, 2, 2], material: 1 }]);
        cells.insert([1, 1, 1], 2);
        assert_eq!(merge(&cells).len(), 4);
    }
}
