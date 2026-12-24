//! A ray query over a volume. Its components stepping cell by cell share all but how they step
//! ([`walks`]).
use crate::edges::{ray_query, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub mod walks;

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over a volume.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
