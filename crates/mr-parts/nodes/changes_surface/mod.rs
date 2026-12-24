//! A world kept up to date by its changes, as a heightfield and a volume.
use crate::edges::{heightfield, voxel_volume, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesSurface: "A world kept up to date by its changes, as a heightfield and a volume.";
    takes { changes: geometry::Value }
    gives { heightfield: heightfield::Value, filled: voxel_volume::Value }
    form: &[MetaField::IS_COMPARED],
}
