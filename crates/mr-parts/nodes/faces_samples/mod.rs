//! Faces sampled at the samples of a view.
use crate::edges::{camera_data, faces, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Faces sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<faces::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<faces::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
