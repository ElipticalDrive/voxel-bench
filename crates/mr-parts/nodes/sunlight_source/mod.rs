//! Makes sunlight.
use crate::edges::the_world::lighting::sunlight;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes sunlight.",
        outputs: vec![EdgeOf::of::<sunlight::Sunlight>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
