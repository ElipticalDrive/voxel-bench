//! Triangles seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, ray_query, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Triangles seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<triangles::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
