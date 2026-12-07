//! Makes triangles.
use crate::edges::triangles;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes triangles.",
        outputs: vec![EdgeOf::of::<triangles::Value>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
