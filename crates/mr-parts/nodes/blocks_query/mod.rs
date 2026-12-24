//! A ray query over blocks.
use crate::edges::{blocks, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    BlocksQuery: "A ray query over blocks.";
    takes { blocks: blocks::Value }
    gives { query: ray_query::Value }
    form: &[MetaField::IS_COMPARED],
}
