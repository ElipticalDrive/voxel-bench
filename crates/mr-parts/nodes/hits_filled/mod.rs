//! Hits of a view at every pixel, of which those at half of the pixels count as not cast. In a
//! graph's reference the node casting half of the rays is replaced by its own type's reference,
//! which casts at every pixel, and this type's reference keeps every hit: the two together give
//! the hits cast at every pixel.
use crate::edges::{camera_data, ray_query};
use mr_core::{EdgeOf, MetaField, NodeType};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Hits of a view at every pixel, from hits of which those at the pixels of odd x + y (one colour of a checkerboard) count as not cast: a technique must not read them, whatever they hold. Ideal: at every pixel the hit cast there.",
        inputs: vec![EdgeOf::of::<ray_query::laid::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
