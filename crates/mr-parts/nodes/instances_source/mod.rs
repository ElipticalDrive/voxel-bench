//! Makes instances.
use crate::edges::instances;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes instances.",
        outputs: vec![EdgeOf::of::<instances::Value>()],
        form: &[MetaField::IS_SOURCE],
        ..Default::default()
    }
}
