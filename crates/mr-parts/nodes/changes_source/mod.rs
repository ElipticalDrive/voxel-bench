//! Makes world changes.
use crate::edges::{contract, world_changes};
use mr_core::{CheckedBy, EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes world changes.",
        inputs: vec![],
        outputs: vec![EdgeOf::of::<world_changes::Value>()],
        checked_by: vec![CheckedBy { inputs: vec![EdgeOf::of::<world_changes::Value>()], outputs: vec![EdgeOf::of::<contract::Value>()] }],
        form: &[MetaField {
            name: "is",
            doc: "A generator of sampled values for the checks, or a source compared with the references of its type (which probe its contract).",
            values: &[
                MetaValue { name: "generator", meaning: Some(Meaning::Generator) },
                MetaValue { name: "technique", meaning: Some(Meaning::Compared) },
            ],
        }],
    }
}
