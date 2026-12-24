//! A ray query over a heightfield.
pub mod march;

use crate::edges::{heightfield, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "A ray query over a heightfield.",
        inputs: vec![EdgeOf::of::<heightfield::Value>()],
        outputs: vec![EdgeOf::of::<ray_query::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
