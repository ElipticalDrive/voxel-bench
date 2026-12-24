//! A world's points, kept from batch to batch: the centre of every solid cell with at least one
//! side facing an empty cell, one point of size 1 each. Only the changed cells and their six
//! neighbours are looked at, a point gone filled by the last one (so in an order the changes
//! made): a batch's work grows with its changes, not with the world.
use std::collections::HashMap;
use std::sync::Arc;

use crate::edges::{
    points::{self, Point},
    the_world::geometry::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// A cell itself, then its six neighbours.
const NEAR: [[i32; 3]; 7] =
    [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

fn step(cell: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|a| cell[a] + by[a])
}

#[derive(Default)]
struct Node {
    /// The solid cells and their materials.
    cells: HashMap<[i32; 3], u16>,
    points: points::Value,
    /// Each point's place in `points`, by its cell.
    at: HashMap<[i32; 3], usize>,
    /// The list given before `points`. The program holds the last list given while the next is
    /// made, so patching that one would copy it whole; this one is brought up to date instead.
    spare: points::Value,
    /// The places in `points` written since it was `spare`.
    wrote: Vec<usize>,
}

impl Node {
    /// Makes `points` a list nobody else holds, the same as the last one given: the one given
    /// before it, with what was written since; a copy only if that one is still held too.
    fn turn(&mut self) {
        std::mem::swap(&mut self.points, &mut self.spare);
        let last = &self.spare;
        if let Some(old) = Arc::get_mut(&mut self.points) {
            old.truncate(last.len());
            let kept = old.len();
            self.wrote.iter().filter(|&&i| i < kept).for_each(|&i| old[i] = last[i]);
            old.extend_from_slice(&last[kept..]);
        } else {
            self.points = Arc::new(last.to_vec());
        }
        self.wrote.clear();
    }

    /// Makes the point of `cell` what the cells say: there while the cell is solid and one of
    /// its neighbours empty, of the cell's material.
    fn refresh(&mut self, cell: [i32; 3]) {
        let open = || NEAR[1..].iter().any(|&s| !self.cells.contains_key(&step(cell, s)));
        let want = self.cells.get(&cell).copied().filter(|_| open());
        let list = Arc::make_mut(&mut self.points);
        match (want, self.at.get(&cell).copied()) {
            (Some(material), Some(i)) if list[i].material != material => {
                list[i].material = material;
                self.wrote.push(i);
            }
            (Some(material), None) => {
                self.at.insert(cell, list.len());
                self.wrote.push(list.len());
                list.push(Point { centre: cell.map(|c| c as f32 + 0.5), size: 1.0, material });
            }
            (None, Some(i)) => {
                self.at.remove(&cell);
                list.swap_remove(i);
                if let Some(moved) = list.get(i) {
                    self.at.insert(moved.cell(), i);
                    self.wrote.push(i);
                }
            }
            _ => {}
        }
    }

    fn change(&mut self, changes: &[Change]) {
        if changes.is_empty() {
            return;
        }
        self.turn();
        for &Change { cell, material } in changes {
            let was = self.cells.get(&cell).copied().unwrap_or(0);
            geometry::put(&mut self.cells, cell, material);
            // A cell solid before and after hides and shows no neighbour.
            let near = match (was, material) {
                _ if was == material => 0,
                (0, _) | (_, 0) => NEAR.len(),
                _ => 1,
            };
            NEAR[..near].iter().for_each(|&s| self.refresh(step(cell, s)));
        }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &geometry::Value = io.input(0);
        self.change(changes);
        io.put::<points::Value>(0, self.points.clone());
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![points::port("points")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("points", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "The centre of every solid cell facing an empty one, patched around each change.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// Applies `batch`, then holds the node to `all`, every solid cell: the points stand in the
    /// cells a scan of them all finds, each point where `at` says; it wrote at most one place
    /// for each cell looked at, in the list given before the one held, not in a copy.
    fn hold(node: &mut Node, all: &mut BTreeMap<[i32; 3], u16>, batch: &[([i32; 3], u16)]) {
        let held = node.points.clone();
        let spare = Arc::as_ptr(&node.spare);
        node.change(&batch.iter().map(|&c| c.into()).collect::<Vec<_>>());
        if !batch.is_empty() {
            assert_eq!(Arc::as_ptr(&node.points), spare, "copied");
            assert!(!Arc::ptr_eq(&held, &node.points));
            assert!(node.wrote.len() <= NEAR.len() * batch.len());
        }
        all.extend(batch.iter().copied());
        all.retain(|_, m| *m != 0);
        let open = |&[x, y, z]: &[i32; 3]| {
            let along = |d| [[x + d, y, z], [x, y + d, z], [x, y, z + d]];
            !along(-1).iter().chain(&along(1)).all(|c| all.contains_key(c))
        };
        let mut want: Vec<_> =
            all.iter().filter(|(c, _)| open(c)).map(|(&c, &m)| (c, m)).collect();
        want.sort_by_key(|&([x, y, z], _)| [z, y, x]);
        assert_eq!(points::covered(&node.points), want);
        assert_eq!(node.at.len(), node.points.len());
        for (i, p) in node.points.iter().enumerate() {
            assert!(node.at[&p.cell()] == i && p.size == 1.0);
        }
    }

    /// A cube of 27 cells, its middle emptied and filled again, a face cell recoloured, the same
    /// set again, no change, an empty cell emptied, a hidden cell recoloured and then laid open,
    /// everything cleared.
    #[test]
    fn a_cube_changed_by_hand() {
        let cube: Vec<_> = (0..27).map(|i| ([i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1], 1)).collect();
        let clear: Vec<_> = cube.iter().map(|&(c, _)| (c, 0)).collect();
        let (mut node, mut all) = Default::default();
        let mut then = |batch: &[_], points: usize| {
            hold(&mut node, &mut all, batch);
            assert_eq!(node.points.len(), points);
        };
        then(&cube, 26);
        then(&[([0, 0, 0], 0)], 26);
        then(&[([0, 0, 0], 1)], 26);
        then(&[([1, 0, 0], 2)], 26);
        then(&[([1, 0, 0], 2)], 26);
        then(&[], 26);
        then(&[([5, 5, 5], 0)], 26);
        then(&[([0, 0, 0], 3)], 26);
        then(&[([1, 0, 0], 0)], 26);
        then(&clear, 0);
    }

    /// Batches made at random in a small cube, so cells hide and show each other often.
    #[test]
    fn batches_at_random() {
        let mut s = 3u64;
        for _ in 0..100 {
            let mut r = |m: u32| mr_seeded::next(&mut s) % m;
            let span = 2 + r(6);
            let (mut node, mut all) = Default::default();
            for _ in 0..20 {
                let mut batch = BTreeMap::new();
                for _ in 0..r(60) {
                    let cell = [0; 3].map(|_: i32| r(span) as i32 - 1);
                    batch.insert(cell, if r(3) == 0 { 0 } else { 1 + r(4) as u16 });
                }
                hold(&mut node, &mut all, &batch.into_iter().collect::<Vec<_>>());
            }
        }
    }
}
