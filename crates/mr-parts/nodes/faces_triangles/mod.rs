//! Triangles made of faces.
use crate::edges::{faces, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Triangles made of faces: two for each face, in the faces' order, the corners of its square wound to face as it does, its material kept.",
        inputs: vec![EdgeOf::of::<faces::Value>()],
        outputs: vec![EdgeOf::of::<triangles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
