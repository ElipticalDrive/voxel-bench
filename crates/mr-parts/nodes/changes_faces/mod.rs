//! The faces of a world kept up to date by its changes.
use crate::edges::{faces, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The faces of a world kept up to date by its changes.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<faces::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
