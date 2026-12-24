//! Triangles made of quads.
use crate::edges::{quads, triangles};
use mr_core::MetaField;

mr_core::node_type! {
    QuadsTriangles: "Triangles made of quads: two for each quad, in the quads' order (quad i gives 2i and 2i+1), the corners of its rectangle wound so that the cross product points along its normal, its material kept.";
    takes { quads: quads::Value }
    gives { triangles: triangles::Value }
    form: &[MetaField::IS_COMPARED],
}
