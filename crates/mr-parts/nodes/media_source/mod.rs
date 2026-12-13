//! Makes a world's media.
use crate::edges::the_world::lighting::media;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes a world's media.",
        outputs: vec![EdgeOf::shown::<media::Value>(media::CATEGORY)],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
