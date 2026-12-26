//! A ray query seen through a camera: the hit of each sample of a view. A component whose rays are
//! not the camera's own through the pixels' centres gives the camera whose they are, `camera`:
//! the hit of a pixel lies at its `t` along that one's ray.
use crate::edges::{camera, camera_data, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    QueryHits: "A ray query seen through a camera: the hit of each sample of a view.";
    takes { camera: camera::Value, query: ray_query::Value, view: camera_data::View }
    may_take { hint: ray_query::laid::Value }
    gives { hits: ray_query::laid::Value }
    may_give { camera: camera::Value }
    of { hits: [query] }
    cases { camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}
