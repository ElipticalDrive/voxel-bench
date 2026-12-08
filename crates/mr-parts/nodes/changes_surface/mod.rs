//! A world kept up to date by its changes, as a heightfield and a volume.
use crate::edges::{heightfield, voxel_volume, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A world kept up to date by its changes, as a heightfield and a volume.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<voxel_volume::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
