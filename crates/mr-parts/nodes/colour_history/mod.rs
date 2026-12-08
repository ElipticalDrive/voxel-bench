//! Blends a view's colours with those given the frame before (an output wired back to an input
//! by a late edge), one pixel with the same pixel.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Blends a view's colours with those given the frame before, pixel by pixel.",
        inputs: vec![EdgeOf::of::<field::Value<Rgb>>(), EdgeOf::of::<field::Value<Rgb>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
