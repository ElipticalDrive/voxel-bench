//! A ray query over blocks.
use crate::edges::{blocks, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over blocks.",
        inputs: vec![EdgeOf::of::<blocks::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
