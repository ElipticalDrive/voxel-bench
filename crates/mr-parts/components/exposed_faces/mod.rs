//! The world's exposed faces: keeps the cells the world changes set and gives every side of a
//! solid cell whose neighbour there is empty. Knob `update`: 1 (default) patches the faces
//! around each changed cell (its own six and the six facing it); 0 finds them all afresh.
//! Both give the same faces in the same order (by cell, then side).
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Mode, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node {
    patch: bool,
    /// Solid cells and their materials; ordered, so the faces come in the same order each run.
    cells: BTreeMap<[i32; 3], u16>,
    /// The exposed faces by cell and side (an index into [`SIDES`]), with their materials.
    exposed: BTreeMap<([i32; 3], u8), u16>,
    faces: faces::Value,
}

fn step(cell: [i32; 3], side: usize) -> [i32; 3] {
    [0, 1, 2].map(|a| cell[a] + SIDES[side][a] as i32)
}

impl Node {
    /// Makes the faces of `cell` what the cells say.
    fn refresh(&mut self, cell: [i32; 3]) {
        for side in 0..SIDES.len() {
            match self.cells.get(&cell) {
                Some(&m) if !self.cells.contains_key(&step(cell, side)) => self.exposed.insert((cell, side as u8), m),
                _ => self.exposed.remove(&(cell, side as u8)),
            };
        }
    }
    fn rebuild(&mut self) {
        self.exposed.clear();
        let cells: Vec<_> = self.cells.keys().copied().collect();
        for cell in cells {
            self.refresh(cell);
        }
    }
    fn patch(&mut self, changed: impl Iterator<Item = [i32; 3]>) {
        let near: BTreeSet<_> = changed.flat_map(|c| std::iter::once(c).chain((0..SIDES.len()).map(move |s| step(c, s)))).collect();
        for cell in near {
            self.refresh(cell);
        }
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
            if self.patch {
                self.patch(changes.iter().map(|c| c.cell));
            } else {
                self.rebuild();
            }
            let faces = self.exposed.iter().map(|(&(cell, side), &material)| Face { cell, normal: SIDES[side as usize], material });
            self.faces = Arc::new(faces.collect());
        }
        io.put::<faces::Value>(0, self.faces.clone());
    }
}

pub fn component() -> Component {
    Component {
        doc: "Every side of a solid cell facing an empty one, from the world's changes.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![faces::port("faces")],
        knobs: vec![KnobDecl { name: "update", default: 1.0, doc: "1 patches the faces around each change, 0 finds them all afresh", modes: &[Mode { value: 1.0, name: "patch" }, Mode { value: 0.0, name: "rebuild" }] }],
        functions: vec![FnDecl {
            name: "faces",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k: &Knobs| Box::new(Node { patch: k.get("update") != 0.0, ..Node::default() })),
        code: vec![],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
