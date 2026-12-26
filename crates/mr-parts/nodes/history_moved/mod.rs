//! The colours of the frame before, moved to this frame's pixels: each pixel's hit is a point of
//! the world, which the last frame's camera saw at some pixel; where that pixel hit the same cell
//! its colour is taken, elsewhere this frame's own. The structures wire it so: `last` from the
//! colour history's output over a late edge, `last_hits` from the hits over a late edge,
//! `last_camera` a second camera node fed the view by a late edge; the output goes to the colour
//! history's input
//! `last`, so every rejection technique after it works on reprojected colours.
use crate::edges::{camera, camera_data, field, ray_query};
use crate::image::Rgb;
use mr_core::{MetaField, Port};

/// The input `last` of every component of the type: where no frame came before, this frame's own
/// colours, as at a pixel whose hit the last frame did not see.
pub fn last() -> Port {
    field::port::<Rgb>("last").starts_as("colour")
}

mr_core::node_type! {
    HistoryMoved: "Moves the colours of the frame before to the pixels of this frame at which what they show is seen now.";
    takes {
        colour: field::Value<Rgb>,
        last: field::Value<Rgb>,
        hits: ray_query::laid::Value,
        last_hits: ray_query::laid::Value,
        camera: camera::Value,
        last_camera: camera::Value,
        view: camera_data::View,
    }
    before { last_hits: hits, last_camera: camera }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED],
}
