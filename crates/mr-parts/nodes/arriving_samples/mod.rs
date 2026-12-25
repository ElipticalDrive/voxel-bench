//! The light arriving from other surfaces asked at the samples of a view.
use crate::edges::{arriving_light, camera_data, field};
use mr_core::MetaField;

mr_core::node_type! {
    ArrivingSamples: "The light arriving from other surfaces asked at the samples of a view.";
    takes { arriving: arriving_light::Value, view: camera_data::View }
    gives { samples: field::Value<arriving_light::Sample> }
    form: &[MetaField::IS_PROBE],
}
