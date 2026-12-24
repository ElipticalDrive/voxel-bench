//! Blends a view's colours with those given the frame before (an output wired back to an input
//! by a late edge), one pixel with the same pixel.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::MetaField;

/// What is done to the last frame's colour before the blend: references and techniques are
/// compared within one value only (`none`: the history as given).
const REJECTION: MetaField = MetaField {
    name: "rejection",
    doc: "What is done to the last frame's colour before the blend; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

mr_core::node_type! {
    ColourHistory: "Blends a view's colours with those given the frame before, pixel by pixel.";
    takes { colour: field::Value<Rgb>, last: field::Value<Rgb>, view: camera_data::View }
    gives { colour: field::Value<Rgb> }
    form: &[MetaField::IS_COMPARED, REJECTION],
}
