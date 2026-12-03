//! A volume sampled at the samples of a view.
use crate::edges::{camera_data, field, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A volume sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<voxel_volume::Sample>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
