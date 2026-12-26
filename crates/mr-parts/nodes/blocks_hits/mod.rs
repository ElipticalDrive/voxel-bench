//! Blocks seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{blocks, camera, camera_data, ray_query};
use mr_core::MetaField;

mr_core::node_type! {
    BlocksHits: "Blocks seen through a camera: the hit of each sample of a view.";
    takes { blocks: blocks::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [blocks] }
    form: &[MetaField::IS_COMPARED],
}
