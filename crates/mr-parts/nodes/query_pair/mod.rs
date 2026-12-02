//! One ray query of two.
use crate::edges::ray_query;
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "One ray query of two.",
        inputs: vec![EdgeOf::of::<ray_query::Value>(), EdgeOf::of::<ray_query::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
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
