//! A ray query over a world kept up to date by its changes.
use crate::edges::{ray_query, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesQuery: "A ray query over a world kept up to date by its changes.";
    takes { changes: geometry::Value }
    gives { query: ray_query::Value }
    cases { ray_query::CONTACT, ray_query::CROSSING, ray_query::TIE }
    form: &[MetaField::IS_COMPARED],
}
