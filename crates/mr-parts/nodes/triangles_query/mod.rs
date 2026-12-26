//! A ray query over triangles. Its components walking a bounding volume hierarchy share all but
//! how it is built ([`two_level`]).
use crate::edges::{instances, ray_query, triangles::{self, reference}};
use mr_core::{Case, MetaField, Mode};

pub mod two_level;

/// A point on an edge or corner ([`reference::EDGE`]), met where rays meet edges and corners: a mesh
/// whose triangles touch, asked along faces and through edges, and copies of one, placed so that
/// they touch as well.
pub const EDGE: Case = Case { made: &[triangles::TOUCHING, instances::WHOLE, ray_query::CONTACTS], ..reference::EDGE };

/// A triangle the ray starts on, so that its `t` is 0: met there, or left out and what lies behind
/// it hit. The rays made for [`EDGE`] start on triangles too: none are made for it again.
pub const START: Case = Case {
    name: "start",
    doc: "a triangle the ray starts on (t = 0): 0 met, 1 missed (what is behind it hit), 2 any",
    answers: &[Mode { value: 0.0, name: "met" }, Mode { value: 1.0, name: "missed" }],
    any: ray_query::any(2.0),
    made: &[],
};

mr_core::node_type! {
    TrianglesQuery: "A ray query over triangles; with `instances` over the mesh's copies they place, triangle k of its n under copy c being the triangle c·n + k with the id c·n + k + 1 (what a copy of the triangles per instance lists; none placed: nothing is met), without them over the mesh once, in place.";
    takes { triangles: triangles::Value }
    may_take { instances: instances::Value }
    gives { query: ray_query::Value }
    of { query: [triangles] }
    cases { EDGE, reference::OVERLAP, reference::PLANE, START }
    form: &[MetaField::IS_COMPARED],
}
