//! The points of a world kept up to date by its changes.
use crate::edges::{points, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesPoints: "The points of a world kept up to date by its changes: the centres of its solid cells, in any order, covering at least those it can be seen through.";
    takes { changes: geometry::Value }
    gives { points: points::Value }
    form: &[MetaField::IS_COMPARED],
}
