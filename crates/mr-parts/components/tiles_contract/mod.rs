//! The reference of tile sources: tiles have nothing to be compared with, so this
//! only probes that each frame's set keeps the contract of tiles
//! (`tiles::breaches`, the test living with the edge type), one breach code per item.
mod known;

use std::sync::Arc;

use crate::edges::{
    contract::{self, Breach},
    tiles::{self, Breaches},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tiles: &tiles::Value = io.input(0);
        let out: Vec<Breach<Breaches>> = tiles::breaches(tiles).into_iter().map(Breach::of).collect();
        io.put::<contract::Value<Breaches>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference of tile sources: the contract of tiles probed at every tile.",
        inputs: vec![tiles::port("tiles")],
        outputs: vec![contract::port::<Breaches>("breaches")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "breaches",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        role: mr_core::Role::Contract,
        known: known::answers,
    }
}
