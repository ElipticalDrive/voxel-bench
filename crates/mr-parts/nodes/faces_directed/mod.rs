//! The faces whose front a viewpoint can be on.
use crate::edges::{camera_data, faces};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The faces whose front the viewpoint (the view's eye) can be on: a face is kept where the eye is on the side its normal points to of its plane, or in it; the others dropped, the kept in the order given.",
        inputs: vec![EdgeOf::of::<faces::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<faces::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
