//! How open the sky is asked at the samples of a view.
use crate::edges::{camera_data, field, sky_openness};
use mr_core::MetaField;

mr_core::node_type! {
    OpennessSamples: "How open the sky is asked at the samples of a view.";
    takes { openness: sky_openness::Value, view: camera_data::View }
    gives { samples: field::Value<sky_openness::Sample> }
    form: &[MetaField::IS_PROBE],
}
