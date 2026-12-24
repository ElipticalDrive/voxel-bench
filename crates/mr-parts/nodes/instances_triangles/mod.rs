//! A copy of triangles per instance.
use crate::edges::{instances, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A copy of the triangles per instance, listed copy by copy: triangle c·n + k is triangle k of n placed by instance c, each corner computed in f64 and rounded to f32 last, its material and parts kept. So a hit's triangle id names copy (id−1) div n and triangle (id−1) mod n; copies placed alike tie as the triangles type says (the first listed). c·n + 1 must fit u32.",
        inputs: vec![EdgeOf::of::<instances::Value>(), EdgeOf::of::<triangles::Value>()],
        outputs: vec![EdgeOf::of::<triangles::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
