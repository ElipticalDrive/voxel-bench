//! Probes world changes for breaches of their contract: the reference of world-change sources.
use crate::edges::{contract, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesBreaches: "Probes world changes for breaches of their contract: the reference of world-change sources.";
    takes { changes: geometry::Value }
    gives { breaches: contract::Value }
    form: &[MetaField::IS_REFERENCE],
}
