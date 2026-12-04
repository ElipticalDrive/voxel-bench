//! The reference of a world's points: the centre of every solid cell with at least one side
//! facing an empty cell, one point of size 1 each, by cell (z, y, x) order of the cells' map.
//! Cells with all six neighbours solid are left out: no ray from outside reaches them.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    points::{self, Point},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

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
        let mut out = vec![];
        for (&cell, &material) in &self.0 {
            if SIDES.iter().any(|s| !self.0.contains_key(&[0, 1, 2].map(|a| cell[a] + s[a]))) {
                out.push(Point { centre: cell.map(|c| c as f32 + 0.5), size: 1.0, material });
            }
        }
        io.put::<points::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![points::port("points")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("points", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the centre of every solid cell with a side facing an empty one.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}
