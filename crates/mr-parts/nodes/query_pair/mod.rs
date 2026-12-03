//! One ray query of two.
use crate::edges::ray_query;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "One ray query of two.",
        inputs: vec![EdgeOf::of::<ray_query::Value>(), EdgeOf::of::<ray_query::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
