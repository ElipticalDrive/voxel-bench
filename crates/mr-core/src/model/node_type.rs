//! Node types: what a node is to the checks, and the form of its metadata.
use super::*;

/// What a node is to the checks of components ([`crate::check`]): the four meanings the checks
/// know. A component's type is the edge types of its inputs and outputs (port names aside);
/// the checks compare each node with a reference of its type, on inputs generators make, open
/// outputs turned into stored values by probes. A node type's metadata form says which of its
/// values carry which meaning ([`MetaValue::meaning`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// A reference of its type: written for clarity, trusted through its known answers
    /// ([`Component::known`]) before anything is scored against it; it may also stand in for
    /// its outputs' types as an input of another check. A source (no inputs) has nothing to be
    /// compared with: its type's references are those of the node types its type declares
    /// ([`NodeType::checked_by`]), taking its outputs, which only probe that a value keeps its edge type's contract (the contract's
    /// test lives with the edge type), each element of their output zero words where kept,
    /// else a breach in its type's measure.
    Reference,
    /// One compared with a reference of its type.
    Compared,
    /// Makes sampled values of its outputs' types for the checks: no input it needs; a knob
    /// `seed`, if declared, chooses the sample, and every frame may give new values.
    Generator,
    /// Turns the value on its one input (a type of open functions) into stored values by
    /// calling it at sampled points, the same points for the same knobs and frame size (a
    /// knob `seed`, if declared, chooses them). Placed with the component it probes, so it
    /// has code in every API it is offered for.
    Probe,
}

/// A value a field of a node type's metadata form allows, and the meaning to the checks it
/// carries, if any.
#[derive(Clone, Copy, Debug)]
pub struct MetaValue {
    /// The value's name, as a node states it.
    pub name: &'static str,
    /// What it means to the checks, if anything.
    pub meaning: Option<Meaning>,
}

/// A field of a node type's metadata form: every node of the type states one of its values.
#[derive(Clone, Copy, Debug)]
pub struct MetaField {
    /// The field's name.
    pub name: &'static str,
    /// What the field says of a node.
    pub doc: &'static str,
    /// The values it allows.
    pub values: &'static [MetaValue],
}

/// An edge type as a node type names it: its Rust type and that type's name.
#[derive(Clone, Copy, Debug)]
pub struct EdgeOf {
    /// The edge type's Rust type.
    pub ty: TypeId,
    /// Its name, for diagnostics.
    pub ty_name: &'static str,
}

impl EdgeOf {
    /// The edge type of Rust type `T`.
    pub fn of<T: Any>() -> EdgeOf {
        EdgeOf { ty: TypeId::of::<T>(), ty_name: std::any::type_name::<T>() }
    }
}

/// A node type, declared once as a part of the library: what its nodes take and give (edge
/// types, port names and order aside) and the form of the metadata every node of it states
/// ([`Component::meta`]). A component's type is found from its ports ([`crate::meta`]).
#[derive(Clone, Debug)]
pub struct NodeType {
    /// What the node type is.
    pub doc: &'static str,
    /// The edge types its nodes take, in no order of ports.
    pub inputs: Vec<EdgeOf>,
    /// The edge types its nodes give.
    pub outputs: Vec<EdgeOf>,
    /// On a source's type (no inputs): the node types whose references check that its outputs
    /// keep their contract; empty where none does, and on every other type.
    pub checked_by: Vec<CheckedBy>,
    /// The form of the metadata every node of the type states.
    pub form: &'static [MetaField],
}

/// A node type whose references check the contract of a source, named by what a node type is:
/// the edge types it takes (the source's outputs) and gives.
#[derive(Clone, Debug)]
pub struct CheckedBy {
    /// The edge types it takes, in no order of ports.
    pub inputs: Vec<EdgeOf>,
    /// The edge types it gives.
    pub outputs: Vec<EdgeOf>,
}

/// Gives a node type's declaration.
pub type MakeNodeType = fn() -> NodeType;
