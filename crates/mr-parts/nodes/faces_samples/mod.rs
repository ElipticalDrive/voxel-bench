//! Faces sampled at the samples of a view.
use crate::edges::{camera_data, faces, field};
use mr_core::MetaField;

mr_core::node_type! {
    FacesSamples: "Faces sampled at the samples of a view.";
    takes { faces: faces::Value, view: camera_data::View }
    gives { samples: field::Value<faces::Sample> }
    form: &[MetaField::IS_PROBE],
}
