//! Blocks seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{blocks, camera, camera_data, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Blocks seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<blocks::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
