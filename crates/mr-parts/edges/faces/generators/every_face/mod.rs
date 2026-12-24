//! The reference face set: the world's cells kept from its changes, and every side of a
//! solid cell whose neighbour there is empty, found by looking at every cell.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    the_world::geometry::{self, SIDES, beside},
};
use mr_core::{Component, DynNode, Io};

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

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![faces::port("faces")],
        functions: vec![geometry::from_changes("faces")],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: every side of a solid cell facing an empty one.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}

pub type Is<'s> = crate::nodes::changes_faces::ChangesFaces<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
