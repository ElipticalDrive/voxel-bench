//! A ray query over triangles.
use crate::edges::{ray_query, triangles};
use mr_core::MetaField;

mr_core::node_type! {
    TrianglesQuery: "A ray query over triangles.";
    takes { triangles: triangles::Value }
    gives { query: ray_query::Value }
    form: &[MetaField::IS_COMPARED],
}
