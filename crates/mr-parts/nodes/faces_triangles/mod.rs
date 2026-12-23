//! Triangles made of faces, with the view whose requested features (textures) they are made
//! with.
use crate::edges::{camera_data, faces, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Triangles made of faces: two for each face, in the faces' order, the corners of its square wound to face as it does, its material kept.",
        inputs: vec![EdgeOf::of::<faces::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<triangles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
