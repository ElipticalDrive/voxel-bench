//! Makes colours for each sample of a view.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::MetaField;

mr_core::node_type! {
    ViewColours: "Makes colours for each sample of a view.";
    takes { view: camera_data::View }
    gives { colour: field::Value<Rgb> }
    form: &[MetaField::IS_SOURCE],
}
