//! Hits of a view with the pixels not cast filled from those cast.
use crate::edges::{camera_data, field, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Hits of a view, half of them cast, with the others filled from their cast neighbours: the pixels of odd x + y (one colour of a checkerboard) are taken as not cast whatever they hold, and each holds the hit nearest the eye among its neighbours left, above, right and below inside the frame (a hit before a miss, the first in that order among equally near ones); the pixels cast are kept. Lossy by design against hits cast at every pixel.",
        inputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<field::Value<ray_query::Hit>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
