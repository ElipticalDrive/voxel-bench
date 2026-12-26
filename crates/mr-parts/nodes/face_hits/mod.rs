//! Faces seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, faces, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    FaceHits: "Faces seen through a camera: the hit of each sample of a view.";
    takes { faces: faces::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [faces] }
    form: &[MetaField::IS_COMPARED],
}
