//! The tiles of a view still to ask: from the hits given the frame before (by a late edge), the
//! world's changes seen through a camera, and the view.
use crate::edges::{camera, camera_data, ray_query, tiles, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    HitsTiles: "The tiles of a view still to ask, from the hits of the frame before, the world's changes seen through a camera and the view.";
    takes {
        hits: ray_query::laid::Value,
        changes: geometry::Value,
        camera: camera::Value,
        view: camera_data::View,
    }
    same { [hits, changes] }
    gives { tiles: tiles::Value }
    form: &[MetaField::IS_COMPARED],
}
