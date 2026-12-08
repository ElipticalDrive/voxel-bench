//! A ray query over a world kept up to date by its changes.
use crate::edges::{ray_query, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over a world kept up to date by its changes.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
