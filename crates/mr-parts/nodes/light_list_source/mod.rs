//! Makes a world's list of lights.
use crate::edges::the_world::lighting::lights;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes a world's list of lights.",
        outputs: vec![EdgeOf::of::<lights::Value>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
