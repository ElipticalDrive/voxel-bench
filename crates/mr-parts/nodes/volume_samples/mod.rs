//! A volume sampled at the samples of a view: its cells, what its `empty` says of boxes, and
//! walks with its cursor.
use crate::edges::{camera_data, field, voxel_volume};
use mr_core::MetaField;

mr_core::node_type! {
    VolumeSamples: "A volume sampled at the samples of a view: its cells, what its `empty` says of \
              boxes, and walks with its cursor.";
    takes { volume: voxel_volume::Value, view: camera_data::View }
    gives {
        samples: field::Value<voxel_volume::Sample>,
        empty: field::Value<voxel_volume::BoxSample>,
        cursor: field::Value<voxel_volume::WalkSample>,
    }
    form: &[MetaField::IS_PROBE],
}
