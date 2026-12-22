//! Points seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, field, points, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Points seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<points::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
