//! Points seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, points, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    PointsHits: "Points seen through a camera: the hit of each sample of a view.";
    takes { points: points::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [points] }
    form: &[MetaField::IS_COMPARED],
}
