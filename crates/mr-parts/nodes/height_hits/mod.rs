//! A heightfield seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, field, heightfield, ray_query};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A heightfield seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<camera::Value>(), EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>()],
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
