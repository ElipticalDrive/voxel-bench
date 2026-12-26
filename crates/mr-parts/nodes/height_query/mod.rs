//! A ray query over a heightfield.
pub mod march;

use crate::edges::{heightfield, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    HeightQuery: "A ray query over a heightfield.";
    takes { heightfield: heightfield::Value }
    gives { query: ray_query::Value }
    cases { ray_query::CONTACT, ray_query::CROSSING, ray_query::TIE }
    form: &[MetaField::IS_COMPARED],
}
