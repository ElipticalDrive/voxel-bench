//! The core: what every part of the bench shares. It names no component and no edge type; what
//! it needs to know of one, the part declares.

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
