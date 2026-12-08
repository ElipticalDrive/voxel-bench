//! The tiles of a view still to ask: from the hits given the frame before (by a late edge), the
//! world's changes seen through a camera, and the view.
use crate::edges::{camera, camera_data, field, ray_query, tiles, the_world::geometry};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The tiles of a view still to ask, from the hits of the frame before, the world's changes seen through a camera and the view.",
        inputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<geometry::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<tiles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
