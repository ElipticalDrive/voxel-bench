//! A volume kept up to date by its changes.
use crate::edges::{voxel_volume, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesVolume: "A volume kept up to date by its changes.";
    takes { changes: geometry::Value }
    gives { volume: voxel_volume::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The world's changes are what a storage of this type is kept by.
impl voxel_volume::kept::Changes for geometry::Value {
    fn each(&self) -> impl Iterator<Item = ([i32; 3], u16)> + '_ {
        self.iter().map(|c| (c.cell, c.material))
    }
}
