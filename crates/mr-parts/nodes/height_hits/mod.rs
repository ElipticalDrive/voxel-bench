//! A heightfield seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, heightfield, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    HeightHits: "A heightfield seen through a camera: the hit of each sample of a view.";
    takes { camera: camera::Value, heightfield: heightfield::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [heightfield] }
    form: &[MetaField::IS_COMPARED],
}
