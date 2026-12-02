//! Makes views.
use crate::edges::camera_data;
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes views.",
        inputs: vec![],
        outputs: vec![EdgeOf::of::<camera_data::View>()],
        checked_by: vec![],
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
