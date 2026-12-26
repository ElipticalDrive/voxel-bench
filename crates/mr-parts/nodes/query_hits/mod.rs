//! A ray query seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    QueryHits: "A ray query seen through a camera: the hit of each sample of a view.";
    takes { camera: camera::Value, query: ray_query::Value, view: camera_data::View }
    may_take { hint: ray_query::laid::Value }
    gives { hits: ray_query::laid::Value }
    of { hits: [query] }
    form: &[MetaField::IS_COMPARED],
}
