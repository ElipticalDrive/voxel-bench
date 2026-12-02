//! Makes world changes.
use crate::edges::world_changes;
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes world changes.",
        inputs: vec![],
        outputs: vec![EdgeOf::of::<world_changes::Value>()],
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
