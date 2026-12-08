//! Maps a view's colours to shown ones.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{EdgeOf, MetaField, NodeType};

/// What the mapping is: its references and techniques are compared within one value only.
const EFFECT: MetaField = MetaField {
    name: "effect",
    doc: "What the mapping does; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Maps a view's colours to shown ones.",
        inputs: vec![EdgeOf::of::<field::Value<Rgb>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED, EFFECT],
        ..Default::default()
    }
}
