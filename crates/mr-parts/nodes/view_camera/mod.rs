//! A camera for a view.
use crate::edges::{camera, camera_data};
use mr_core::{EdgeOf, MetaField, NodeType};

/// The projection a camera makes of the view: a node is compared only with references of its
/// own projection.
const PROJECTION: MetaField = MetaField {
    name: "projection",
    doc: "How the camera's rays leave the view; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A camera for a view.",
        inputs: vec![EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<camera::Value>()],
        form: &[MetaField::IS_COMPARED, PROJECTION],
        ..Default::default()
    }
}
