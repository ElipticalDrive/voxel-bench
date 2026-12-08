//! The boxes of a world kept up to date by its changes.
use crate::edges::{blocks, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The boxes of a world kept up to date by its changes: boxes of whole cells, of one material each, in any cut, covering at least the solid cells it can be seen through.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<blocks::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
