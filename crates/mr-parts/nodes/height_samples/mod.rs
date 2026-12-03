//! A heightfield sampled at the samples of a view.
use crate::edges::{camera_data, field, heightfield};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A heightfield sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<heightfield::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
