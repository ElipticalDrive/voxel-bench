//! The structure being split, and what is read of its nodes.
use std::collections::HashMap;

use crate::{Component, Library, gate::Gate, structure::{End, BuiltStructure, NodeSpec}, input::Input};

/// A structure being split, its gates and input nodes nodes of it.
pub(super) struct Whole<'a> {
    pub(super) structure: &'a BuiltStructure,
    lib: &'a Library,
    pub(super) gates: &'a [Gate],
    inputs: &'a [Input],
    /// Per id, the first node of that id.
    index: HashMap<&'a str, usize>,
}

impl<'a> Whole<'a> {
    pub(super) fn new(structure: &'a BuiltStructure, lib: &'a Library, gates: &'a [Gate], inputs: &'a [Input]) -> Whole<'a> {
        let index = structure.nodes.iter().enumerate().rev().map(|(i, n)| (n.id.as_str(), i)).collect();
        Whole { structure, lib, gates, inputs, index }
    }

    /// The node of id `id`.
    pub(super) fn node(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// The node `end` is an end at.
    pub(super) fn at(&self, end: &End) -> Option<usize> {
        self.node(&end.node)
    }

    pub(super) fn is_input(&self, n: usize) -> bool {
        self.inputs.iter().any(|i| i.node == self.structure.nodes[n].id)
    }

    pub(super) fn is_gate(&self, n: usize) -> bool {
        self.gates.iter().any(|g| g.node == self.structure.nodes[n].id)
    }

    /// Whether node `n` is a gate standing on an edge, not a far machine's run.
    pub(super) fn is_on_edge(&self, n: usize) -> bool {
        self.gates.iter().any(|g| g.node == self.structure.nodes[n].id && g.far().is_none())
    }

    /// Whether an ordinary edge from `a` to `b` makes them one part's. An input node joins no
    /// parts by being read: whoever reads it, at whatever time, reads the value the caller set
    /// (the gates of its edge are that edge, so its part).
    pub(super) fn joins(&self, a: usize, b: usize) -> bool {
        !self.is_input(a) || self.is_on_edge(b)
    }

    /// What `node` declares; none of an unknown component, refused by the program it falls in.
    pub(super) fn component(&self, node: &NodeSpec) -> Option<Component> {
        match (self.gates.iter().find(|g| g.node == node.id), self.inputs.iter().find(|i| i.node == node.id)) {
            (Some(g), _) => Some(g.component(self.lib)),
            (_, Some(i)) => Some(i.component(self.lib)),
            _ => crate::parts::component(self.lib, self.structure, node),
        }
    }
}
