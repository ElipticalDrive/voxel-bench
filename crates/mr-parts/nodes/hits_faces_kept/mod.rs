//! A set of faces kept across frames: the faces a view's hits meet joined with a set given
//! (the frame before's, by a late edge), each checked against a volume, beside the hits drawn
//! the frame before.
use crate::edges::{faces, field, ray_query, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The faces a view's hits meet joined with a set given (the frame before's), each still exposed in a volume.",
        inputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<faces::Value>(), EdgeOf::of::<voxel_volume::Value>(), EdgeOf::of::<field::Value<ray_query::Hit>>()],
        outputs: vec![EdgeOf::of::<faces::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
