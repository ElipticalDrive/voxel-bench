//! The shares of a world's lights asked at the samples of a view.
use crate::edges::{camera_data, field, light_share};
use mr_core::MetaField;

mr_core::node_type! {
    ShareSamples: "The shares of a world's lights asked at the samples of a view.";
    takes { share: light_share::Value, view: camera_data::View }
    gives { samples: field::Value<light_share::Sample> }
    form: &[MetaField::IS_PROBE],
}
