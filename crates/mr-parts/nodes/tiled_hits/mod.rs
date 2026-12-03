//! Casts a view's rays tile by tile through a camera into a ray query over a volume, giving the hits and the tiles still to do.
use crate::edges::{camera, camera_data, field, ray_query, tiles, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Casts a view's rays tile by tile through a camera into a ray query over a volume, giving the hits and the tiles still to do.",
        inputs: vec![EdgeOf::of::<tiles::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<ray_query::Value>(), EdgeOf::of::<voxel_volume::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<tiles::Value>(), EdgeOf::of::<field::Value<ray_query::Hit>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
