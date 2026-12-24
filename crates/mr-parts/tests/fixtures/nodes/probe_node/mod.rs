//! A node type the binding tests add to a copy of the tree: nodes giving the probe value, with
//! a metadata form of its own (a field no other type has, and values no other type allows).
use crate::edges::probe_edge::ProbeValue;
use mr_core::{Meaning, MetaField, MetaValue};

mr_core::node_type! {
    ProbeNode: "Gives the probe value.";
    takes {}
    gives { value: ProbeValue }
    form: &[
        MetaField { name: "is", doc: "What it is: a fixture is not checked, stated by its value; a checked one would be compared.", values: &[MetaValue { name: "fixture", meaning: None }, MetaValue { name: "checked_fixture", meaning: Some(Meaning::Compared) }], ..MetaField::NONE },
        MetaField {
            name: "made",
            doc: "How its value is made.",
            values: &[MetaValue { name: "constant", meaning: None }, MetaValue { name: "counted", meaning: None }],
            ..MetaField::NONE
        },
    ],
}
