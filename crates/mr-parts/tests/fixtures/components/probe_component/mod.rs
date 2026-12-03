//! A component the binding tests add to a copy of the tree; it uses the probe edge type.
use crate::edges::probe_edge::ProbeValue;
use mr_core::{Component, DynNode, FnDecl, Io, Out, Port, Write};

struct Probe;

impl DynNode for Probe {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, ProbeValue(7));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Produces the probe value.",
        inputs: vec![],
        outputs: vec![Port::of::<ProbeValue>("value")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "produce",
            domain: mr_core::Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|_| Box::new(Probe)),
        code: vec![],
        meta: &[("is", "fixture"), ("made", "constant")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
