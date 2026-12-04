//! Points sampled at the samples of a view.
use crate::edges::{camera_data, faces, field, points};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Points sampled at the samples of a view: what the cells they stand in show.",
        inputs: vec![EdgeOf::of::<points::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<faces::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
