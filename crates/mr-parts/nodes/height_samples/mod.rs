//! A heightfield sampled at the samples of a view.
use crate::edges::{camera_data, field, heightfield};
use mr_core::MetaField;

mr_core::node_type! {
    HeightSamples: "A heightfield sampled at the samples of a view.";
    takes { heightfield: heightfield::Value, view: camera_data::View }
    gives { samples: field::Value<heightfield::Sample> }
    form: &[MetaField::IS_PROBE],
}
