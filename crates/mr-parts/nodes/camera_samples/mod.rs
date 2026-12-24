//! A camera sampled at the samples of a view.
use crate::edges::{camera, camera_data, field};
use mr_core::MetaField;

mr_core::node_type! {
    CameraSamples: "A camera sampled at the samples of a view.";
    takes { camera: camera::Value, view: camera_data::View }
    gives { rays: field::Value<camera::Sample> }
    form: &[MetaField::IS_PROBE],
}
