//! A copy of triangles per instance.
use crate::edges::{instances, triangles};
use mr_core::MetaField;

mr_core::node_type! {
    InstancesTriangles: "A copy of the triangles per instance, listed copy by copy: triangle c·n + k is triangle k of n placed by instance c, each corner computed in double-f32 arithmetic (about 48 significant bits, the same words in every API) and rounded to f32 last, its material and parts kept. So a hit's triangle id names copy (id−1) div n and triangle (id−1) mod n; copies placed alike tie as the triangles type says (the first listed). c·n + 1 must fit u32.";
    takes { instances: instances::Value, triangles: triangles::Value }
    gives { triangles: triangles::Value }
    of { triangles: [triangles] }
    form: &[MetaField::IS_COMPARED],
}
