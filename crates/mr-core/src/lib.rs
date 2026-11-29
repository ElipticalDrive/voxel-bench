//! The core: what every part of the bench shares, and the system that drives the parts. It
//! names no component and no edge type; what it needs to know of one, the part declares.

pub mod compile;
pub mod gpu;
pub mod graph;
pub mod image;
pub mod math;
pub mod model;

pub use compile::{Invalid, Program};
pub use graph::Graph;
pub use image::Image;
pub use math::{Ray, Rgb, Screen, Vec3};
pub use model::{
    Access, Component, Domain, DynNode, FnDecl, GpuElement, Io, KnobDecl, Knobs, Library, Need,
    Observer, Out, Port, Read, Stored, Value, Write,
};

/// What a part of the library is. Roles (storage, shading, walk, ...) are not kinds: they only
/// group components for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A kind of reusable unit; a node is an instance of one in a graph.
    Component,
    /// The contract of what an edge carries.
    EdgeType,
}

/// One part found in the library: its directory name is its name.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub name: &'static str,
    pub kind: PartKind,
}
