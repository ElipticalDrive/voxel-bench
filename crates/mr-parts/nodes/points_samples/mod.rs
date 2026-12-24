//! Points sampled at the samples of a view.
use crate::edges::{camera_data, faces, field, points};
use mr_core::MetaField;

mr_core::node_type! {
    PointsSamples: "Points sampled at the samples of a view: what the cells they stand in show.";
    takes { points: points::Value, view: camera_data::View }
    gives { samples: field::Value<faces::Sample> }
    form: &[MetaField::IS_PROBE],
}
