//! What media do to the light is asked over stretches of a camera's rays.
use crate::edges::{camera, camera_data, field, medium_stretch};
use mr_core::MetaField;

mr_core::node_type! {
    StretchSamples: "What media do to the light is asked over stretches of a camera's rays.";
    takes { stretch: medium_stretch::Value, view: camera_data::View, camera: camera::Value }
    gives { samples: field::Value<medium_stretch::Sample> }
    form: &[MetaField::IS_PROBE],
}
