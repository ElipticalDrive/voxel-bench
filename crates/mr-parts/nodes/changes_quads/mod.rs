//! The quads of a world kept up to date by its changes.
use crate::edges::{quads, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The quads of a world kept up to date by its changes: rectangles of its exposed faces, of one material and normal each, in any cut.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<quads::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
