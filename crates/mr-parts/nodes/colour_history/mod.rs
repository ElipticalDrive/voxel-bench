//! Blends a view's colours with those given the frame before (an output wired back to an input
//! by a late edge), one pixel with the same pixel.
use crate::edges::{camera_data, field};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Blends a view's colours with those given the frame before, pixel by pixel.",
        inputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>(), EdgeOf::of::<field::Value<[f32; 3]>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
