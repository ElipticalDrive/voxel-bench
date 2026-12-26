//! A ray query asked at the samples of a view.
use crate::edges::{camera_data, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    QuerySamples: "A ray query asked at the samples of a view.";
    takes { query: ray_query::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [query] }
    form: &[MetaField::IS_PROBE],
}
