//! Boxes sampled at the samples of a view.
use crate::edges::{blocks, camera_data, faces, field};
use mr_core::MetaField;

mr_core::node_type! {
    BlocksSamples: "Boxes sampled at the samples of a view: what the cells they cover show.";
    takes { blocks: blocks::Value, view: camera_data::View }
    gives { samples: field::Value<faces::Sample> }
    form: &[MetaField::IS_PROBE],
}
