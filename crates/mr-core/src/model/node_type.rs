//! Node types: what a node is to the checks, and the form of its metadata.
use super::*;

/// What a node is to the checks of components ([`crate::check`]): the four meanings the checks
/// know. A component states its type ([`Component::is`](field@Component::is));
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
    /// Makes sampled values of its outputs' types for the checks, an input it has made by other
    /// generators (the hits of a query along a camera's rays); a knob
    /// `seed`, if declared, chooses the sample, and every run may give new values.
    Generator,
    /// Turns the value on the input it states ([`Component::probes`](field@Component::probes);
    /// mostly a type of open functions) into stored values by calling it at sampled points,
    /// the same points for the same knobs and grid size (a knob `seed`, if declared, chooses
    /// them). Placed with the component it probes, so it has code in every API it is offered
    /// for.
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

impl MetaValue {
    /// `reference`: a reference of its type ([`Meaning::Reference`]).
    pub const REFERENCE: MetaValue =
        MetaValue { name: "reference", meaning: Some(Meaning::Reference) };
    /// `technique`: compared with a reference of its type ([`Meaning::Compared`]).
    pub const TECHNIQUE: MetaValue =
        MetaValue { name: "technique", meaning: Some(Meaning::Compared) };
    /// `generator`: makes sampled values for the checks ([`Meaning::Generator`]).
    pub(crate) const GENERATOR: MetaValue =
        MetaValue { name: "generator", meaning: Some(Meaning::Generator) };
    /// `probe`: turns an open value into stored values for the checks ([`Meaning::Probe`]).
    const PROBE: MetaValue = MetaValue { name: "probe", meaning: Some(Meaning::Probe) };
}

/// A field of a node type's metadata form: every node of the type states one of its values, or
/// is given the field's default where the form states one.
#[derive(Clone, Copy, Debug)]
pub struct MetaField {
    /// The field's name.
    pub name: &'static str,
    /// What the field says of a node.
    pub doc: &'static str,
    /// The values it allows; none for a subtype ([`MetaField::subtype`]).
    pub values: &'static [MetaValue],
    /// The value a node not stating the field has, one of `values`; none: every node states
    /// it ([`crate::meta::fit`]). None for a subtype.
    pub default: Option<&'static str>,
    /// Whether the field is a subtype: the type lists no values of it and no default; every
    /// node states one, the values that exist being those its type's references state, each
    /// reference declaring its own. A node is compared only with references of its type
    /// stating the same value, and a node compared stating a value no reference of its type
    /// states is refused ([`crate::check::references_of`], [`crate::meta::refused`]).
    pub subtype: bool,
}

impl MetaField {
    /// A field stating nothing: no name, doc or values, no default (a declaration states what
    /// differs: `..MetaField::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: MetaField = MetaField { name: "", doc: "", values: &[], default: None, subtype: false };
}

impl Default for MetaField {
    fn default() -> MetaField {
        MetaField::NONE
    }
}

impl MetaField {
    /// The field `is` of a type whose nodes are references or techniques compared with one, or
    /// generators an edge type supplies that make its values from others' for the checks.
    pub const IS_COMPARED: MetaField = MetaField {
        name: "is",
        doc: "A reference of the type, a technique compared with one, or a generator making values for the checks.",
        values: &[MetaValue::REFERENCE, MetaValue::TECHNIQUE, MetaValue::GENERATOR],
        default: None,
        subtype: false,
    };
    /// The field `is` of a type whose nodes are only references.
    pub const IS_REFERENCE: MetaField = MetaField {
        name: "is",
        doc: "A reference of the type.",
        values: &[MetaValue::REFERENCE],
        default: None,
        subtype: false,
    };
    /// The field `is` of a source's type: generators, or sources compared with the references
    /// of the types it is checked by ([`NodeType::checked_by`]).
    pub const IS_SOURCE: MetaField = MetaField {
        name: "is",
        doc: "A generator of sampled values for the checks, or a source compared with the references of its type (which probe its contract).",
        values: &[MetaValue::GENERATOR, MetaValue::TECHNIQUE],
        default: None,
        subtype: false,
    };
    /// The field `is` of a probe's type.
    pub const IS_PROBE: MetaField = MetaField {
        name: "is",
        doc: "A probe turning an open value into stored values for the checks.",
        values: &[MetaValue::PROBE],
        default: None,
        subtype: false,
    };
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

/// Of which components a statement of a node type holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Of every one.
    All,
    /// Of some, whichever state so.
    Some,
}

/// An input of a node type: its name, its edge type and which of four kinds it is, by whether
/// every component of the type has it or some do, and whether all that have it need it or some of
/// those. What a component states of it is its own port of that name: it has the input where it
/// has the port, and needs it where the port is needed always ([`crate::Need::Always`]). A
/// component stating otherwise than the kind allows is refused by the input's name
/// ([`crate::meta::refused`]).
#[derive(Clone, Copy, Debug)]
pub struct InputOf {
    /// Its name.
    pub name: &'static str,
    /// Its edge type.
    pub edge: EdgeOf,
    /// The components that have it.
    pub had: Among,
    /// Of those that have it, the ones that need it connected.
    pub needed: Among,
    /// Whether it is a list of members of its edge type ([`crate::Port::list`](fn@crate::Port::list)):
    /// its kind is then of the list as a whole, connected where it has a member.
    pub list: bool,
}

impl InputOf {
    /// An input every component has and needs.
    pub fn new(name: &'static str, edge: EdgeOf) -> InputOf {
        InputOf { name, edge, had: Among::All, needed: Among::All, list: false }
    }
    /// One only some components have.
    pub fn had_by_some(self) -> InputOf {
        InputOf { had: Among::Some, ..self }
    }
    /// One only some of the components that have it need.
    pub fn needed_by_some(self) -> InputOf {
        InputOf { needed: Among::Some, ..self }
    }
    /// One that is a list ([`crate::Port::list`](fn@crate::Port::list)).
    pub fn list(self) -> InputOf {
        InputOf { list: true, ..self }
    }
    /// Its kind in words, to follow its name; nothing of one every component has and needs.
    pub fn kind(&self) -> &'static str {
        match (self.had, self.needed) {
            (Among::All, Among::All) => "",
            (Among::All, Among::Some) => ", needed by some components",
            (Among::Some, Among::All) => ", in some components, needed by those",
            (Among::Some, Among::Some) => ", in some components, needed by some of those",
        }
    }
}

/// An output of a node type: its name, its edge type and whether every component of the type
/// gives it or some do. One given by some is compared with nothing where the reference judging a
/// component does not give it, which its score says ([`crate::check::Score::uncompared`]).
#[derive(Clone, Copy, Debug)]
pub struct OutputOf {
    /// Its name.
    pub name: &'static str,
    /// Its edge type.
    pub edge: EdgeOf,
    /// The components that give it.
    pub given: Among,
}

impl OutputOf {
    /// An output every component gives.
    pub fn new(name: &'static str, edge: EdgeOf) -> OutputOf {
        OutputOf { name, edge, given: Among::All }
    }
    /// One only some components give.
    pub fn given_by_some(self) -> OutputOf {
        OutputOf { given: Among::Some, ..self }
    }
    /// Its kind in words, to follow its name; nothing of one every component gives.
    pub fn kind(&self) -> &'static str {
        match self.given {
            Among::All => "",
            Among::Some => ", given by some components",
        }
    }
}

/// A node type, declared once as a part of the library: its contract, naming every input and
/// output any component of it can have, in no order, each with its edge type and its kind
/// ([`InputOf`], [`OutputOf`]), and the form of the metadata every node of it states
/// ([`Component::meta`]). A component states which type it is of
/// ([`Component::is`](field@Component::is)), and its ports have the names of the type's. Its
/// `Default` states nothing (no edge types, checks or form): a declaration states what differs
/// (`..Default::default()`), its form always: it offers a value carrying a meaning to the checks
/// (one of the fields `is`, such as [`MetaField::IS_COMPARED`]), else every component of the
/// type is refused ([`crate::meta::offers_meaning`]), so being unchecked is always stated, by a
/// value of the form carrying none.
#[derive(Clone, Debug, Default)]
pub struct NodeType {
    /// What the node type is.
    pub doc: &'static str,
    /// Which type it is, whatever its ports: the Rust type of its placed node, which
    /// [`node_type!`](crate::node_type) declares with it (of one made by hand, any type of its
    /// own). One without is refused ([`crate::meta::refused`]).
    pub is: Option<TypeId>,
    /// Every input a component of it can have.
    pub inputs: Vec<InputOf>,
    /// Groups of inputs, by name, expected to be of the same data (hits, and the query they were
    /// asked of): a check feeds the inputs of a group from one source ([`crate::check`]). An
    /// input stands in one group at most; one a component lacks is none of its own.
    pub same: Vec<Vec<&'static str>>,
    /// Per output, by name, the inputs its data comes from, by theirs (of hits, the query they were
    /// asked of, not the camera): what its identity is followed back through
    /// ([`crate::identity`]). Asked by [`NodeType::data_of`], which says where none need be stated.
    pub of: Vec<(&'static str, Vec<&'static str>)>,
    /// Inputs that are the value another input had in the run before, by name, each with that
    /// other one's (the hits of the frame before, of the hits): a check feeds the first what the
    /// second was fed the run before ([`crate::check`]). One a component has without the other is
    /// fed as any input.
    pub before: Vec<(&'static str, &'static str)>,
    /// Every output a component of it can give.
    pub outputs: Vec<OutputOf>,
    /// On a source's type (no inputs): the node types whose references check that its outputs
    /// keep their contract; empty where none does, and on every other type.
    pub checked_by: Vec<CheckedBy>,
    /// Each corner case known to arise in it, with its possible answers: described here alone. One
    /// is added as a technique brings it up; that only known ones are listed is a known limit.
    pub cases: Vec<crate::Case>,
    /// The form of the metadata every node of the type states; it offers a value carrying a
    /// meaning to the checks ([`crate::meta::offers_meaning`]).
    pub form: &'static [MetaField],
}

impl NodeType {
    /// The inputs the data of its output `output` comes from: those it states
    /// ([`NodeType::of`](field@NodeType::of)), else its only input, or none where it has none.
    /// `None`: it has several and states nothing, refused where that output's data is asked for by a group of
    /// [`NodeType::same`](field@NodeType::same) ([`crate::meta::refused`]).
    pub fn data_of(&self, output: &str) -> Option<Vec<&'static str>> {
        let stated = self.of.iter().find(|(o, _)| *o == output).map(|(_, inputs)| inputs.clone());
        stated.or_else(|| (self.inputs.len() < 2).then(|| self.inputs.iter().map(|i| i.name).collect()))
    }
}

/// A node type whose references check the contract of a source, named by the edge types alone:
/// those it takes (the source's outputs) and gives.
#[derive(Clone, Debug)]
pub struct CheckedBy {
    /// The edge types it takes, in no order of ports: those of the outputs every such source
    /// gives.
    pub inputs: Vec<EdgeOf>,
    /// The edge types it gives.
    pub outputs: Vec<EdgeOf>,
}

/// Gives a node type's declaration.
pub type MakeNodeType = fn() -> NodeType;
