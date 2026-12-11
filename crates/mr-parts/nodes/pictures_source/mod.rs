//! Makes the textures of the materials' faces.
use crate::edges::the_world::materials::pictures;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes the textures of the materials' faces.",
        outputs: vec![EdgeOf::of::<pictures::Value>()],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
