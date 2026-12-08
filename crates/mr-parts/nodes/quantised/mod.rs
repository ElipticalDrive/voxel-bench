//! Quantises a view's colours to 8 bits per channel, as a display takes them.
use crate::edges::{camera_data, colour8, field};
use crate::image::Rgb;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Quantises a view's colours to 8 bits per channel, as a display takes them.",
        inputs: vec![EdgeOf::of::<field::Value<Rgb>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<colour8::Rgb8>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
