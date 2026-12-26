//! Maps a view's colours to shown ones, led by each pixel's hit (its distance, whether it is a
//! miss) beside its colour.
use crate::edges::{camera_data, field, ray_query};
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
    DistanceTone: "Maps a view's colours to shown ones, led by each pixel's hit beside its colour.";
    takes { colour: field::Value<Rgb>, hits: ray_query::laid::Value, view: camera_data::View }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED, EFFECT],
}
