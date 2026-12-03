//! The reference face set: the world's cells kept from its changes, and every side of a
//! solid cell whose neighbour there is empty, found by looking at every cell.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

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
        let mut faces = vec![];
        for (&cell, &material) in &self.0 {
            for normal in SIDES {
                let next = [0, 1, 2].map(|a| cell[a] + normal[a] as i32);
                if !self.0.contains_key(&next) {
                    faces.push(Face { cell, normal, material });
                }
            }
        }
        io.put::<faces::Value>(0, Arc::new(faces));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: every side of a solid cell facing an empty one.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![faces::port("faces")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "faces",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|_| Box::new(Node::default())),
        code: vec![],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
