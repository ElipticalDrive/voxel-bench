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

/// The world's changes are what a storage of this type is kept by.
impl voxel_volume::kept::Changes for world_changes::Value {
    fn each(&self) -> impl Iterator<Item = ([i32; 3], u16)> + '_ {
        self.iter().map(|c| (c.cell, c.material))
    }
}
