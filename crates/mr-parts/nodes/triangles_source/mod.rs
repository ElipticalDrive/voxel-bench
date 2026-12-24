//! Makes triangles.
use crate::edges::triangles;
use mr_core::MetaField;

mr_core::node_type! {
    TrianglesSource: "Makes triangles.";
    takes {}
    gives { triangles: triangles::Value }
    form: &[MetaField::IS_SOURCE],
}
