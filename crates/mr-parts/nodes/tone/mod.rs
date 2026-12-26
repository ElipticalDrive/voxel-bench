//! Maps a view's colours to shown ones.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::MetaField;

/// What the mapping is: its references and techniques are compared within one value only.
const EFFECT: MetaField = MetaField {
    name: "effect",
    doc: "What the mapping does; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

mr_core::node_type! {
    Tone: "Maps a view's colours to shown ones.";
    takes { colour: field::Value<Rgb>, view: camera_data::View }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED, EFFECT],
}
