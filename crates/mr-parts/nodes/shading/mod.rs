//! Shades a view's hits with materials and lights.
use crate::edges::{camera_data, field, the_world::lighting::sky, the_world::materials, ray_query};
use crate::image::Rgb;
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials and lights.",
        inputs: vec![EdgeOf::of::<materials::Value>(), EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<camera_data::View>(), EdgeOf::of::<sky::Lights>()],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
