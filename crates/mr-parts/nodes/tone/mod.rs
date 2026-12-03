//! Maps a view's colours to shown ones.
use crate::edges::{camera_data, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Maps a view's colours to shown ones.",
        inputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
