//! The reference of a world's boxes: every non-empty cell its own block of one cell, by cell
//! (z, y, x) order of the cells' map. The cut that merges nothing.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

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
        let out = self.0.iter().map(|(&cell, &material)| Block { cell, extent: [1, 1, 1], material }).collect();
        io.put::<blocks::Value>(0, Arc::new(out));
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
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: every non-empty cell its own box of one cell.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}
