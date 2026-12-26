//! A ray query over triangles. Its components walking a bounding volume hierarchy share all but
//! how it is built ([`two_level`]).
use crate::edges::{instances, ray_query, triangles};
use mr_core::MetaField;

pub mod two_level;

mr_core::node_type! {
    TrianglesQuery: "A ray query over triangles; with `instances` over the mesh's copies they place, triangle k of its n under copy c being the triangle c·n + k with the id c·n + k + 1 (what a copy of the triangles per instance lists; none placed: nothing is met), without them over the mesh once, in place.";
    takes { triangles: triangles::Value }
    may_take { instances: instances::Value }
    gives { query: ray_query::Value }
    of { query: [triangles] }
    form: &[MetaField::IS_COMPARED],
}
