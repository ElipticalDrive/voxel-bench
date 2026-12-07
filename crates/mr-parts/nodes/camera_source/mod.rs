//! Makes cameras.
use crate::edges::camera;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes cameras.",
        outputs: vec![EdgeOf::of::<camera::Value>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
