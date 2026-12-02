//! Shades a view's hits with materials and lights.
use crate::edges::{camera_data, field, lights, materials, ray_query};
use mr_core::{EdgeOf, Meaning, MetaField, MetaValue, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials and lights.",
        inputs: vec![EdgeOf::of::<materials::Value>(), EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<camera_data::View>(), EdgeOf::of::<lights::Lights>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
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
