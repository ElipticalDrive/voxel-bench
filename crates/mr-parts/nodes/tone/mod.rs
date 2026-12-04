//! Maps a view's colours to shown ones.
use crate::edges::{camera_data, field};
use mr_core::{EdgeOf, MetaField, MetaValue, NodeType};

/// What the mapping is: its references and techniques are compared within one value only.
const EFFECT: MetaField = MetaField {
    name: "effect",
    doc: "What the mapping does: a tone curve, the ACES fit, vignetting, a glow of bright parts.",
    values: &[
        MetaValue { name: "curve", meaning: None },
        MetaValue { name: "aces", meaning: None },
        MetaValue { name: "vignetting", meaning: None },
        MetaValue { name: "glow", meaning: None },
    ],
    default: Some("curve"),
    subtype: true,
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Maps a view's colours to shown ones.",
        inputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
        form: &[MetaField::IS_COMPARED, EFFECT],
        ..Default::default()
    }
}
