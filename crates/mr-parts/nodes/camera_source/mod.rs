//! Makes cameras.
use crate::edges::camera;
use mr_core::MetaField;

mr_core::node_type! {
    CameraSource: "Makes cameras.";
    takes {}
    gives { camera: camera::Value }
    form: &[MetaField::IS_SOURCE],
}
