//! The core: what every part of the bench shares, and the system that drives the parts. It
//! names no component and no edge type; what it needs to know of one, the part declares.

#![warn(missing_docs)]

mod asynchronous;
pub mod backend;
pub mod check;
pub mod sample;
pub mod compile;
pub mod cores;
pub mod far;
pub mod features;
pub mod of_system;
pub mod feed;
pub mod fuzz;
pub mod gate;
pub mod groups;
pub mod guard;
pub mod identity;
pub mod input;
pub mod known;
pub mod lists;
mod lockstep;
pub mod math;
pub mod members;
pub mod meta;
pub mod model;
pub mod on_disk;
mod open_calls;
pub mod parts;
pub mod picked;
pub mod renderer;
pub mod requested;
mod scheduler;
pub mod source;
pub mod speed;
pub mod split;
pub mod stream;
pub mod structure;
pub mod tally;
pub(crate) mod topology;
pub mod wire;
pub mod worker;

pub use backend::{
    ApiDecl, ApiFacts, Backend, OpenApi, opener, Join, Tie, Bind, Buf, Built, Calls, Plan, PlanNode, Reach,
    nearest_key,
};
pub use compile::{Asking, BuildCost, BuildWhen, Builds, EdgeHow, EdgeShown, FnGiven, Failure, Given, Invalid, Keep, Merge, Options, Program, REPLACES, SwapCheck, refuse, unfinished};
pub use on_disk::{BUILDS_LIMIT, Cache, DATA_LIMIT, Kept, KeptFile, Removal, kept_limit, remove_kept, trim_kept};
pub use open_calls::OpenCalls;
pub use split::{Across, Cells, Joins, Split, Splitting, joining};
pub use stream::{Stream, Streaming, Way};
pub use structure::{BuiltStructure, Structure};
pub use math::{Ray, Vec3};
pub use model::{
    Access, Among, ApiType, AsAny, Case, Cases, Category, CheckedBy, Choice, Combine, Component, Covers, Cursor, CursorValue, Declare, Difference, Domain, DynNode, EdgeOf, Element, Empty, Family, Feature, FnDecl, Func, GridSize, GridSize::Extent, Group, InPort, InputOf, Io, Kind, NodeRef,
    Field, Follows, Keeps, KnobDecl, Knobs, Library, Loss, Departs, StatedSteps, Steps, MakeComponent, MakeKnown, MakeNode, MakeNodeType, Meaning, Measure, MetaField, MetaValue, Mode, NodeType, Need, Number, Out, OutPort, OutputOf, in_steps, Parts, Port, ChangesJoin, PILE_FLOOR, end_to_end, Rank, Read, Region, InputKnob, KnobShape, Samplings, Shape, Spacing, Stored, Takes, Tested, TypeFn, TypePart, Use, Value, Within, Write,
    Variant, chosen, chosen_code, code_item, component_maker, component_of, known_maker, measure_of, Combining, CombineCode, NativeCombine, Form, FormCode, NativeForm, node_maker, variant,
};
pub use model::{AtRun, Choices, No, Off, On, offers_chosen};
pub use model::{Chosen, ElementPart, Has, Laid, Members, Nil, Not, Set, Valued, made_with, named};
pub use asynchronous::AskedInRuns;
pub use input::InputElement;
pub use renderer::{InputValue, Isolated, Knob, NodeTime, Renderer, Reply, Restarted, Shot, Status, Unmade};
pub use topology::{Fallback, Machine, RanOn, Topology, UnitSpec};
pub use worker::Worker;

/// What a part of the library is. Roles (storage, shading, walk, ...) are not kinds: they only
/// group components for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A kind of reusable unit; a node is an instance of one in a structure.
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
