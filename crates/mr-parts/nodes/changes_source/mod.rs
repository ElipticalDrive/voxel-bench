//! Makes world changes.
use crate::edges::{contract, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesSource: "Makes world changes.";
    takes {}
    gives { changes: geometry::Value }
    checked_by { (geometry::Value) -> (contract::Value) }
    form: &[MetaField::IS_SOURCE],
}
