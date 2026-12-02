//! Probes world changes for breaches of their contract: the reference of world-change sources.
use crate::edges::{contract, world_changes};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Probes world changes for breaches of their contract: the reference of world-change sources.",
        inputs: vec![EdgeOf::of::<world_changes::Value>()],
        outputs: vec![EdgeOf::of::<contract::Value>()],
        checked_by: vec![],
        form: &[MetaField {
            name: "is",
            doc: "A reference of the type.",
            values: &[
                MetaValue { name: "reference", meaning: Some(Meaning::Reference) },
            ],
        }],
    }
}
