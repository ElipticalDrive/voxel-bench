//! A node type the binding tests add to a copy of the tree: nodes giving the probe value, with
//! a metadata form of its own (a field no other type has, and values no other type allows).
use crate::edges::probe_edge::ProbeValue;
use mr_core::{EdgeOf, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Gives the probe value.",
        outputs: vec![EdgeOf::of::<ProbeValue>()],
        form: &[
            MetaField { name: "is", doc: "What it is: none of its values means anything to the checks.", values: &[MetaValue { name: "fixture", meaning: None }], ..MetaField::NONE },
            MetaField {
                name: "made",
                doc: "How its value is made.",
                values: &[MetaValue { name: "constant", meaning: None }, MetaValue { name: "counted", meaning: None }],
                ..MetaField::NONE
            },
        ],
        ..Default::default()
    }
}
