//! A ray query asked at the samples of a view.
use crate::edges::{camera_data, field, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query asked at the samples of a view.",
        inputs: vec![EdgeOf::of::<ray_query::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>()],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
