//! A camera for a view.
use crate::edges::{camera, camera_data};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A camera for a view.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<camera::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
