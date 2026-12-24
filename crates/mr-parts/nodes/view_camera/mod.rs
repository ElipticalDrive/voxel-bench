//! A camera for a view.
use crate::edges::{camera, camera_data};
use mr_core::MetaField;

/// The projection a camera makes of the view: a node is compared only with references of its
/// own projection.
const PROJECTION: MetaField = MetaField {
    name: "projection",
    doc: "How the camera's rays leave the view; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

mr_core::node_type! {
    ViewCamera: "A camera for a view.";
    takes { view: camera_data::View }
    gives { camera: camera::Value }
    form: &[MetaField::IS_COMPARED, PROJECTION],
}
