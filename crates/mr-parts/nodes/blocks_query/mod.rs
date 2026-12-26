//! A ray query over blocks.
use crate::edges::{blocks, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    BlocksQuery: "A ray query over blocks.";
    takes { blocks: blocks::Value }
    gives { query: ray_query::Value }
    cases { ray_query::CONTACT, ray_query::CROSSING, ray_query::TIE }
    form: &[MetaField::IS_COMPARED],
}
