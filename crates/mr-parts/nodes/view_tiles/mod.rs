//! Divides a view into tiles.
use crate::edges::{camera_data, tiles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Divides a view into tiles.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<tiles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
