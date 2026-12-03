//! The reference of world-change sources: changes have nothing to be compared with, so this
//! only probes that each frame's set keeps the contract of world changes
//! (`world_changes::breaches`, the test living with the edge type), one breach code per item.
mod known;

use std::sync::Arc;

use mr_core::check::Breach;
use crate::edges::{
    contract,
    world_changes::{self},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &world_changes::Value = io.input(0);
        let out: Vec<Breach> = world_changes::breaches(changes).into_iter().map(Breach).collect();
        io.put::<contract::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes")],
        outputs: vec![contract::port("breaches")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("breaches", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference of world-change sources: the contract of world changes probed at every item.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
