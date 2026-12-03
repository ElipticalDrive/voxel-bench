//! A ray query over a volume.
use crate::edges::{ray_query, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over a volume.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
