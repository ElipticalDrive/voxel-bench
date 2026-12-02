//! A ray query over a volume.
use crate::edges::{ray_query, voxel_volume};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over a volume.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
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
