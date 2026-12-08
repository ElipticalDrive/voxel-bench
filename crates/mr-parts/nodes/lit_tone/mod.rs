//! Maps a view's colours to shown ones, led by each pixel's hit beside its colour and by the
//! lights (the sky's colour, towards which a medium between the eye and a hit turns it).
use crate::edges::{camera_data, field, the_world::lighting::sky, ray_query};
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
        doc: "Maps a view's colours to shown ones, led by each pixel's hit beside its colour and by the lights.",
        inputs: vec![
            EdgeOf::of::<field::Value<Rgb>>(),
            EdgeOf::of::<field::Value<ray_query::Hit>>(),
            EdgeOf::of::<sky::Lights>(),
            EdgeOf::of::<camera_data::View>(),
        ],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED, EFFECT],
        ..Default::default()
    }
}
