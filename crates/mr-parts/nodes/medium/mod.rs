//! Sees a view's shaded colours through the world's media: per pixel, the colour some surface
//! technique gave, changed along the camera's ray from the eye to what it met (the query asked
//! again for how far that is, the far distance on a miss) by the media the world's lighting
//! part describes, each lit by the world's lights and sky. Its output is a colour in the form,
//! as every shading's. So the media combine with any surface technique, written once in a
//! technique of this type; what the subtype `medium` says is how the light is taken away and
//! scattered in.
//!
//! Its components share their inputs ([`ports`]).
use crate::edges::{
    camera, camera_data, field,
    ray_query,
    the_world::lighting::{lights, media, sky},
};
use crate::image::Rgb;
use mr_core::{EdgeOf, MetaField, NodeType, Port};

/// The subtype: how the light is taken away and scattered in.
const MEDIUM: MetaField = MetaField {
    name: "medium",
    doc: "How the light is taken away and scattered in; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Sees a view's shaded colours through the world's media, lit by its lights and sky: the colour changed along the camera's ray up to what the query meets.",
        inputs: vec![
            EdgeOf::of::<field::Value<Rgb>>(),
            EdgeOf::of::<camera_data::View>(),
            EdgeOf::of::<sky::Lights>(),
            EdgeOf::of::<lights::Value>(),
            EdgeOf::shown::<media::Value>(media::CATEGORY),
            EdgeOf::of::<camera::Value>(),
            EdgeOf::of::<ray_query::Value>(),
        ],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED, MEDIUM],
        ..Default::default()
    }
}

/// The inputs of a component of this type, in this order: `colour` (the shaded colours),
/// `view`, `sky` (the sky's light, as `sky`), `lights` (the list, declaring `lights::WGSL`),
/// `media` (the list, only with media), `camera`, `query`.
pub fn ports(sky: Port) -> Vec<Port> {
    vec![
        field::port::<Rgb>("colour"),
        camera_data::port("view"),
        sky,
        lights::reading("lights"),
        media::reading("media").only_with(media::MEDIA),
        camera::port("camera"),
        ray_query::port("query"),
    ]
}
