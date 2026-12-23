//! A heightfield seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, heightfield, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A heightfield seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<camera::Value>(), EdgeOf::of::<heightfield::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
