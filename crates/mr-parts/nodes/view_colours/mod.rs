//! Makes colours for each sample of a view.
use crate::edges::{camera_data, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes colours for each sample of a view.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
