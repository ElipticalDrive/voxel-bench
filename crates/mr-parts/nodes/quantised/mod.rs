//! Quantises a view's colours to 8 bits per channel, as a display takes them.
use crate::edges::{camera_data, colour8, field};
use crate::image::Rgb;
use mr_core::MetaField;

mr_core::node_type! {
    Quantised: "Quantises a view's colours to 8 bits per channel, as a display takes them.";
    takes { colour: field::Value<Rgb>, view: camera_data::View }
    gives { colour: field::Value<colour8::Rgb8> }
    form: &[MetaField::IS_COMPARED],
}
