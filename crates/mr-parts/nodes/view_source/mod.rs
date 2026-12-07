//! Makes views.
use crate::edges::camera_data;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes views.",
        outputs: vec![EdgeOf::of::<camera_data::View>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
