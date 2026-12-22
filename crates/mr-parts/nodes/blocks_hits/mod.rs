//! Blocks seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{blocks, camera, camera_data, field, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Blocks seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<blocks::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
