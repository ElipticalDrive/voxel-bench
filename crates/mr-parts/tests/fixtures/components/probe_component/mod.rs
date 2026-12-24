//! A component the binding tests add to a copy of the tree; it uses the probe edge type.
use crate::edges::probe_edge::ProbeValue;
use mr_core::{Component, DynNode, FnDecl, Io, Out, Port, Write};

struct Probe;

impl DynNode for Probe {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, ProbeValue(7));
    }
}

pub type Is<'s> = crate::nodes::probe_node::ProbeNode<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![Port::of::<ProbeValue>("value")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("produce", mr_core::Domain::Once)
        }],
        meta: &[("is", "fixture"), ("made", "constant")],
        ..Component::new("Produces the probe value.", mr_core::node_maker(|_| Box::new(Probe)))
    }
}
