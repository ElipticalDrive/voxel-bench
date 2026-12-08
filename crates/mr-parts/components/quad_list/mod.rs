//! The reference of a world's quads: every side of a solid cell facing an empty one, each its own
//! quad of one face, by cell (z, y, x) order of the cells' map, then side. The cut that
//! merges nothing.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    quads::{self, Quad},
    the_world::geometry,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &geometry::Value = io.input(0);
        geometry::keep(&mut self.0, changes);
        let mut out = vec![];
        for (&cell, &material) in &self.0 {
            for normal in SIDES {
                let next = [0, 1, 2].map(|a| cell[a] + normal[a] as i32);
                if !self.0.contains_key(&next) {
                    out.push(Quad { cell, normal, extent: [1, 1], material });
                }
            }
        }
        io.put::<quads::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![quads::port("quads")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("quads", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: every side of a solid cell facing an empty one, each its own quad.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}
