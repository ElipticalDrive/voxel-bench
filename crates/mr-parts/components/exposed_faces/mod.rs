//! The world's exposed faces: keeps the cells the world changes set and gives every side of a
//! solid cell whose neighbour there is empty. Rebuilt whole when anything changes.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node {
    /// Solid cells and their materials; ordered, so the faces come in the same order each run.
    cells: BTreeMap<[i32; 3], u16>,
    faces: faces::Value,
}

impl Node {
    fn rebuild(&mut self) {
        let mut out = vec![];
        for (&cell, &material) in &self.cells {
            for normal in SIDES {
                let next = [0, 1, 2].map(|a| cell[a] + normal[a] as i32);
                if !self.cells.contains_key(&next) {
                    out.push(Face { cell, normal, material });
                }
            }
        }
        self.faces = Arc::new(out);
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
            self.rebuild();
        }
        io.put::<faces::Value>(0, self.faces.clone());
    }
}

pub fn component() -> Component {
    Component {
        doc: "Every side of a solid cell facing an empty one, from the world's changes.",
        inputs: vec![world_changes::port("changes")],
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
        new: |_| Box::<Node>::default(),
        code: vec![],
    }
}
