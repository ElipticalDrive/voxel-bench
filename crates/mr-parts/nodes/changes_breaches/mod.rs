//! Probes world changes for breaches of their contract: the reference of world-change sources.
use crate::edges::{contract, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Probes world changes for breaches of their contract: the reference of world-change sources.",
        inputs: vec![EdgeOf::of::<geometry::Value>()],
        outputs: vec![EdgeOf::of::<contract::Value>()],
        form: &[MetaField::IS_REFERENCE],
        ..Default::default()
    }
}
