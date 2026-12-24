//! The reference face set: the world's cells kept from its changes, and every side of a
//! solid cell whose neighbour there is empty, found by looking at every cell.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    the_world::geometry::{self, SIDES, beside},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &geometry::Value = io.input(0);
        geometry::Cells::apply(&mut self.0, changes);
        let mut faces = vec![];
        for (&cell, &material) in &self.0 {
            for normal in SIDES {
                if !self.0.contains_key(&beside(cell, normal)) {
                    faces.push(Face { cell, normal, material });
                }
            }
        }
        io.put::<faces::Value>(0, Arc::new(faces));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![faces::port("faces")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("faces", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: every side of a solid cell facing an empty one.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}
