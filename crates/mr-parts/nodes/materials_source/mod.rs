//! Makes materials.
use crate::edges::materials;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes materials.",
        outputs: vec![EdgeOf::of::<materials::Value>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
