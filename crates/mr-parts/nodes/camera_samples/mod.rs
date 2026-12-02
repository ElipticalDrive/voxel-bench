//! A camera sampled at the samples of a view.
use crate::edges::{camera, camera_data, field};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A camera sampled at the samples of a view.",
        inputs: vec![EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<camera::Sample>>()],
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
