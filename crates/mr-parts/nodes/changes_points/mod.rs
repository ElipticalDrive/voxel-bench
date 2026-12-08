//! The points of a world kept up to date by its changes.
use crate::edges::{points, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The points of a world kept up to date by its changes: the centres of its solid cells, in any order, covering at least those it can be seen through.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<points::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
