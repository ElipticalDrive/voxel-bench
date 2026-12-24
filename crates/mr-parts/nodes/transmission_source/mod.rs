//! Makes the share of light each of a world's materials lets through.
use crate::edges::the_world::materials::transmission;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes the share of light each material lets through.",
        outputs: vec![EdgeOf::of::<transmission::Value>()],
        form: &[MetaField::IS_SOURCE],
        ..Default::default()
    }
}
