//! A set of faces kept across frames: the faces a view's hits meet joined with a set given
//! (the frame before's, by a late edge), each checked against a volume, beside the hits drawn
//! the frame before.
use crate::edges::{faces, ray_query, voxel_volume};
use mr_core::MetaField;

mr_core::node_type! {
    HitsFacesKept: "The faces a view's hits meet joined with a set given (the frame before's), each still exposed in a volume.";
    takes {
        hits: ray_query::laid::Value,
        last: faces::Value,
        volume: voxel_volume::Value,
        drawn: ray_query::laid::Value,
    }
    same { [hits, volume] }
    gives { faces: faces::Value }
    of { faces: [hits, last, volume] }
    form: &[MetaField::IS_COMPARED],
}
