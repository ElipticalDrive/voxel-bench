//! Makes lights.
use crate::edges::the_world::lighting::sky;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes lights.",
        outputs: vec![EdgeOf::of::<sky::Lights>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
