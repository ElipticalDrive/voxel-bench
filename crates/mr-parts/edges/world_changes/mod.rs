//! Changes to the world this frame: a set of items, each one cell set to a material (0 =
//! empty). The initial world arrives as changes from an empty one.
use std::sync::Arc;

use mr_core::Port;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub cell: [i32; 3],
    pub material: u16,
}

/// What a world-changes edge carries: this frame's items, in order (a later change to a cell
/// wins).
pub type Value = Arc<Vec<Change>>;

/// A port carrying world changes.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
