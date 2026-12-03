//! A node type the binding tests add to a copy of the tree: nodes giving the probe value, with
//! a metadata form of its own (a field no other type has, and values no other type allows).
use crate::edges::probe_edge::ProbeValue;
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Gives the probe value.",
        outputs: vec![EdgeOf::of::<ProbeValue>()],
        form: &[
            MetaField { name: "is", doc: "What it is: a fixture is not checked, stated by its value; a checked one would be compared.", values: &[MetaValue { name: "fixture", meaning: None }, MetaValue { name: "checked_fixture", meaning: Some(Meaning::Compared) }], ..MetaField::NONE },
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
