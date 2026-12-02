//! A world kept up to date by its changes, as a heightfield and a volume.
use crate::edges::{heightfield, voxel_volume, world_changes};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A world kept up to date by its changes, as a heightfield and a volume.",
        inputs: vec![EdgeOf::of::<world_changes::Value>()],
        outputs: vec![EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<voxel_volume::Value>()],
        checked_by: vec![],
        form: &[MetaField {
            name: "is",
            doc: "A reference of the type, or a technique compared with one.",
            values: &[
                MetaValue { name: "reference", meaning: Some(Meaning::Reference) },
                MetaValue { name: "technique", meaning: Some(Meaning::Compared) },
            ],
        }],
    }
}
