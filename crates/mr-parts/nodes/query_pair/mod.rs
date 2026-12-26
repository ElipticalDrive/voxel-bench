//! One ray query of two.
use crate::edges::{ray_query, triangles};
use mr_core::{Case, MetaField, Mode};

/// The two queries' hits at equal t: the first query's, or the second's.
pub const JOIN: Case = Case {
    name: "join",
    doc: "of the two queries' hits at equal t: 0 the first's, 1 the second's",
    answers: &[Mode { value: 0.0, name: "first" }, Mode { value: 1.0, name: "second" }],
    any: None,
    made: &[triangles::CROWDED],
};

mr_core::node_type! {
    QueryPair: "One ray query of two.";
    takes { first: ray_query::Value, second: ray_query::Value }
    gives { query: ray_query::Value }
    of { query: [first, second] }
    cases { JOIN }
    form: &[MetaField::IS_COMPARED],
}
