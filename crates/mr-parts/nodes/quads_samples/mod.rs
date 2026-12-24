//! Quads sampled at the samples of a view.
use crate::edges::{camera_data, faces, field, quads};
use mr_core::MetaField;

mr_core::node_type! {
    QuadsSamples: "Quads sampled at the samples of a view: what the faces they cover show.";
    takes { quads: quads::Value, view: camera_data::View }
    gives { samples: field::Value<faces::Sample> }
    form: &[MetaField::IS_PROBE],
}
