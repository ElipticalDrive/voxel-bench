//! The exposed faces of a world merged greedily into quads: of the faces of one normal, one
//! plane and one material, in the order along the plane's first axis `b` then its second `c`
//! (rows of `b`, rows by `c`), the first not yet taken starts a quad, which grows along `b`
//! as far as faces of that material follow, then along `c` as long as the whole row below is of
//! it too. A quad of one face is a quad. Every frame afresh from the cells kept.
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

/// The quads merging the exposed faces of `cells`.
pub fn merge(cells: &BTreeMap<[i32; 3], u16>) -> Vec<Quad> {
    let mut out = vec![];
    for normal in SIDES {
        let a = normal.iter().position(|&n| n != 0).expect("an axis");
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        // The faces of this side by (plane, c, b).
        let mut left: BTreeMap<(i32, i32, i32), u16> = BTreeMap::new();
        for (&cell, &material) in cells {
            let next = [0, 1, 2].map(|k| cell[k] + normal[k] as i32);
            if !cells.contains_key(&next) {
                left.insert((cell[a], cell[c], cell[b]), material);
            }
        }
        while let Some((&(p, y, x), &m)) = left.iter().next() {
            let mut w = 1;
            while left.get(&(p, y, x + w)) == Some(&m) {
                w += 1;
            }
            let mut h = 1;
            while (0..w).all(|i| left.get(&(p, y + h, x + i)) == Some(&m)) {
                h += 1;
            }
            for j in 0..h {
                for i in 0..w {
                    left.remove(&(p, y + j, x + i));
                }
            }
            let mut cell = [0; 3];
            (cell[a], cell[b], cell[c]) = (p, x, y);
            out.push(Quad { cell, normal, extent: [w as u32, h as u32], material: m });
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
            "The exposed faces merged greedily into quads of one material and normal.",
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

    /// Over random worlds the quads cover exactly the exposed faces, each once, none mixing
    /// materials (the quads' faces are those of the one-face cut).
    #[test]
    fn the_quads_cover_exactly_the_exposed_faces() {
        let mut s = 11u64;
        for round in 0..300 {
            let mut cells = BTreeMap::new();
            for _ in 0..next(&mut s) % 60 {
                let r = |s: &mut u64, m: u32| (next(s) % m) as i32;
                cells.insert([r(&mut s, 5), r(&mut s, 5), r(&mut s, 5)], 1 + (next(&mut s) % 2) as u16);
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
            let got = merge(&cells);
            assert_eq!(quads::covered(&got), want, "round {round}");
            assert!(got.len() <= want.len());
        }
    }
}
