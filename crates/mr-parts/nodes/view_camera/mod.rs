//! A camera for a view.
use crate::edges::{camera, camera_data};
use mr_core::{EdgeOf, MetaField, MetaValue, NodeType};

/// The projection a camera makes of the view: a node is compared only with references of its
/// own projection.
const PROJECTION: MetaField = MetaField {
    name: "projection",
    doc: "How the camera's rays leave the view: from the eye through an image plane (pinhole), parallel (orthographic), or over the full sphere from the eye (panoramic).",
    values: &[
        MetaValue { name: "pinhole", meaning: None },
        MetaValue { name: "orthographic", meaning: None },
        MetaValue { name: "panoramic", meaning: None },
    ],
    default: Some("pinhole"),
    subtype: true,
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
