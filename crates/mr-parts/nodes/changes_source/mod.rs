//! Makes world changes.
use crate::edges::{contract, world_changes};
use mr_core::{CheckedBy, EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Makes world changes.",
        outputs: vec![EdgeOf::of::<world_changes::Value>()],
        checked_by: vec![CheckedBy { inputs: vec![EdgeOf::of::<world_changes::Value>()], outputs: vec![EdgeOf::of::<contract::Value>()] }],
        form: &[MetaField::IS_SOURCE, MetaField::SAMPLES],
        ..Default::default()
    }
}
