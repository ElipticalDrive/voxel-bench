//! A volume sampled at the samples of a view: its cells, what its `empty` says of boxes, and
//! walks with its cursor.
use crate::edges::{camera_data, field, voxel_volume};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A volume sampled at the samples of a view: its cells, what its `empty` says of \
              boxes, and walks with its cursor.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![
            EdgeOf::of::<field::Value<voxel_volume::Sample>>(),
            EdgeOf::of::<field::Value<voxel_volume::BoxSample>>(),
            EdgeOf::of::<field::Value<voxel_volume::WalkSample>>(),
        ],
        form: &[MetaField::IS_PROBE],
        ..Default::default()
    }
}
