//! Makes colours for each sample of a view.
use crate::edges::{camera_data, field};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes colours for each sample of a view.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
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
