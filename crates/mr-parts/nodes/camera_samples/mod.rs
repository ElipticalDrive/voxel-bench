//! A camera sampled at the samples of a view.
use crate::edges::{camera, camera_data, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A camera sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<camera::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
