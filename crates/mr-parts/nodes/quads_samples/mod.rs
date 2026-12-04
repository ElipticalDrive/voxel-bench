//! Quads sampled at the samples of a view.
use crate::edges::{camera_data, faces, field, quads};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Quads sampled at the samples of a view: what the faces they cover show.",
        inputs: vec![EdgeOf::of::<quads::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<faces::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
