//! Makes the levels of means of a world's textures.
use crate::edges::the_world::materials::{levels, pictures};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes the levels of means of a world's textures.",
        inputs: vec![EdgeOf::of::<pictures::Value>()],
        outputs: vec![EdgeOf::of::<levels::Value>()],
        form: &[MetaField::IS_REFERENCE],
        ..Default::default()
    }
}
