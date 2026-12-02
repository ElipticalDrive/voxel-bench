//! A heightfield sampled at the samples of a view.
use crate::edges::{camera_data, field, heightfield};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A heightfield sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<heightfield::Sample>>()],
        checked_by: vec![],
        form: &[MetaField {
            name: "is",
            doc: "A probe turning an open value into stored values for the checks.",
            values: &[
                MetaValue { name: "probe", meaning: Some(Meaning::Probe) },
            ],
        }],
    }
}
