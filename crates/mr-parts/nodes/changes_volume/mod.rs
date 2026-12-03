//! A volume kept up to date by its changes.
use crate::edges::{voxel_volume, world_changes};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A volume kept up to date by its changes.",
        inputs: vec![EdgeOf::of::<world_changes::Value>()],
        outputs: vec![EdgeOf::of::<voxel_volume::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
