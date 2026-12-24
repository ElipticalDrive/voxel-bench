//! Makes views.
use crate::edges::camera_data;
use mr_core::MetaField;

mr_core::node_type! {
    ViewSource: "Makes views.";
    takes {}
    gives { view: camera_data::View }
    form: &[MetaField::IS_SOURCE],
}
