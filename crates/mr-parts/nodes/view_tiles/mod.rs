//! Divides a view into tiles.
use crate::edges::{camera_data, tiles};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Divides a view into tiles.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<tiles::Value>()],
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
