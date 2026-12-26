//! Casts a view's rays tile by tile through a camera into a ray query over a volume, giving the hits and the tiles still to do.
use crate::edges::{camera, camera_data, ray_query, tiles, voxel_volume};
use mr_core::MetaField;

mr_core::node_type! {
    TiledHits: "Casts a view's rays tile by tile through a camera into a ray query over a volume, giving the hits and the tiles still to do.";
    takes {
        tiles: tiles::Value,
        camera: camera::Value,
        query: ray_query::Value,
        volume: voxel_volume::Value,
        view: camera_data::View,
    }
    may_take { first: tiles::Value }
    same { [query, volume] }
    gives { children: tiles::Value, hits: ray_query::laid::Value }
    of { hits: [query] }
    cases { camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}
