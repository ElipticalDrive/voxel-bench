//! Boxes sampled at the samples of a view.
use crate::edges::{blocks, camera_data, faces, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Boxes sampled at the samples of a view: what the cells they cover show.",
        inputs: vec![EdgeOf::of::<blocks::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<faces::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
