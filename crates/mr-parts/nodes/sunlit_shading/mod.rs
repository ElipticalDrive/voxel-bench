//! Shades a view's hits with materials, lights and sunlight, asking a ray query for what lies
//! between a hit and the sun. Its definition: the hit point is the camera's ray for the pixel
//! at the hit's `t`, moved off the face along the hit's orientation by a small offset each
//! component states; the ambient term is the material's colour times the light on the face's
//! side (as the lights state it); the direct term is the material's colour times the sun's
//! strength times max(0, n . toward), where a ray from the hit point towards the sun meets
//! nothing (else 0); a miss shows the sky. What the subtype `light` says is added to that.
use crate::edges::{camera, camera_data, field, lights, materials, ray_query, sunlight};
use mr_core::{EdgeOf, MetaField, MetaValue, NodeType};

/// The subtype: how the terms are put together.
const LIGHT: MetaField = MetaField {
    name: "light",
    doc: "How the terms are put together: `shadowed`, ambient plus direct; `occluded`, the ambient term scaled by the share of short rays from the hit point that meet nothing, plus direct; `bounced`, ambient plus direct plus the material's colour times what one ray drawn per pixel and frame from the hit point brings (the sky, or the ambient and direct terms of the hit it meets).",
    values: &[MetaValue { name: "shadowed", meaning: None }, MetaValue { name: "occluded", meaning: None }, MetaValue { name: "bounced", meaning: None }],
    default: Some("shadowed"),
    subtype: true,
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials, lights and sunlight, asking a ray query for shadows: ambient (the material times the side's light) plus direct (the material times the sun's strength times max(0, n . toward) where the way to the sun is free); the sky on a miss.",
        inputs: vec![
            EdgeOf::of::<materials::Value>(),
            EdgeOf::of::<field::Value<ray_query::Hit>>(),
            EdgeOf::of::<camera_data::View>(),
            EdgeOf::of::<lights::Lights>(),
            EdgeOf::of::<sunlight::Sunlight>(),
            EdgeOf::of::<camera::Value>(),
            EdgeOf::of::<ray_query::Value>(),
        ],
        outputs: vec![EdgeOf::of::<field::Value<[f32; 3]>>()],
        form: &[MetaField::IS_COMPARED, LIGHT],
        ..Default::default()
    }
}
