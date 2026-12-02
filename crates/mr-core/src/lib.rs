//! The core: what every part of the bench shares, and the system that drives the parts. It
//! names no component and no edge type; what it needs to know of one, the part declares.

#![warn(missing_docs)]

mod asynchronous;
pub mod backend;
pub mod check;
pub mod sample;
#[allow(missing_docs)]
pub mod compile;
pub mod features;
#[allow(missing_docs)]
pub mod fuzz;
pub mod gate;
#[allow(missing_docs)]
pub mod graph;
#[allow(missing_docs)]
pub mod guard;
#[allow(missing_docs)]
pub mod input;
#[allow(missing_docs)]
pub mod known;
#[allow(missing_docs)]
pub mod math;
pub mod meta;
#[allow(missing_docs)]
pub mod model;
#[allow(missing_docs)]
pub mod parts;
#[allow(missing_docs)]
pub mod renderer;
#[allow(missing_docs)]
pub mod requested;
#[allow(missing_docs)]
pub mod speed;
#[allow(missing_docs)]
pub mod wire;
pub mod worker;

pub use backend::{
    ApiDecl, ApiFacts, Backend, Tie, Bind, Buf, Built, Cache, Calls, KEPT_LIMIT, Kept, KeptBuild, Plan, PlanNode, Reach, Removal,
    kept_limit, nearest_key, remove_kept, trim_kept,
};
pub use compile::{BuildCost, BuildWhen, Builds, EdgeHow, EdgeShown, FnGiven, Failure, Given, Invalid, Options, Program, REPLACES, SwapCheck, refuse};
pub use graph::Graph;
pub use math::{Ray, Vec3};
pub use model::{
    Access, ApiType, AsAny, Case, Cases, Combine, Component, Container, Cursor, CursorValue, Difference, Domain, DynNode, EdgeOf, Element, Empty, Extent, Family, Feature, FnDecl, Group, Io,
    Field, Keeps, KnobDecl, Knobs, Library, MakeNodeType, Meaning, Measure, MetaField, MetaValue, Mode, NodeType, Need, Number, Out, Parts, Port, Read, Region, Stored, TypeFn, TypePart, Use, Value, Within, Write,
    chosen, chosen_code, measure_of,
};
pub use renderer::{InputValue, Isolated, Knob, Renderer, Reply, Shot, Status, Unmade};
pub use worker::Worker;

/// What a part of the library is. Roles (storage, shading, walk, ...) are not kinds: they only
/// group components for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A kind of reusable unit; a node is an instance of one in a graph.
    Component,
    /// The contract of what an edge carries.
    EdgeType,
    /// What nodes taking and giving some edge types are: the form of their metadata.
    NodeType,
    /// A way of speaking to devices, and its back ends.
    Api,
}

/// One part found in the library: its directory name is its name.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// The part's name: its directory's.
    pub name: &'static str,
    /// What the part is.
    pub kind: PartKind,
}
