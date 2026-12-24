//! Triangles made of quads.
use crate::edges::{quads, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Triangles made of quads: two for each quad, in the quads' order (quad i gives 2i and 2i+1), the corners of its rectangle wound so that the cross product points along its normal, its material kept.",
        inputs: vec![EdgeOf::of::<quads::Value>()],
        outputs: vec![EdgeOf::of::<triangles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
