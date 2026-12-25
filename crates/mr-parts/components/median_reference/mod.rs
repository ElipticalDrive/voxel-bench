//! The reference of the median filter on one finished image: per channel, the nine values of a
//! pixel's 3x3 window (a pixel beyond the frame's edge the edge's own, one past the colours' end
//! black) sorted, and the fifth taken. `radius` below 1 gives the pixel back.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::Component;

struct Node {
    on: bool,
}

crate::called::called!(Node, field::window::run, |node, [x, y], [w, h], colours| {
    if !node.on {
        return field::clamped_at(&colours.values, [x, y], [0, 0], [w, h]);
    }
    let sorted = field::window::sorted(&colours.values, [w.into(), h.into()], x.into(), y.into());
    Rgb(sorted.map(|v| v[4]))
});

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::MEDIAN.to_vec(),
        functions: vec![field::window::function("median_of", &camera_data::PIXELS, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "denoising")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the median filter on one image, each channel's nine window values sorted, the fifth taken.",
            mr_core::node_maker(|k| Box::new(Node { on: k.get("radius") >= 1.0 })),
        )
    }
}
