//! One ray query of two.
use crate::edges::ray_query;
use mr_core::MetaField;

mr_core::node_type! {
    QueryPair: "One ray query of two.";
    takes { first: ray_query::Value, second: ray_query::Value }
    gives { query: ray_query::Value }
    of { query: [first, second] }
    form: &[MetaField::IS_COMPARED],
}
