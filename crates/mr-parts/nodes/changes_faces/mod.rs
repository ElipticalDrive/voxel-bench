//! The faces of a world kept up to date by its changes.
use crate::edges::{faces, world_changes};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The faces of a world kept up to date by its changes.",
        inputs: vec![EdgeOf::of::<world_changes::Value>()],
        outputs: vec![EdgeOf::of::<faces::Value>()],
        checked_by: vec![],
        form: &[MetaField {
            name: "is",
            doc: "A reference of the type, or a technique compared with one.",
            values: &[
                MetaValue { name: "reference", meaning: Some(Meaning::Reference) },
                MetaValue { name: "technique", meaning: Some(Meaning::Compared) },
            ],
        }],
    }
}
