//! Makes lights.
use crate::edges::lights;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes lights.",
        outputs: vec![EdgeOf::of::<lights::Lights>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
