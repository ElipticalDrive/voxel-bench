//! The reference of the median filter on one finished image: per channel, the nine values of a
//! pixel's 3x3 window (a pixel beyond the frame's edge the edge's own, one past the colours' end
//! black) sorted, and the fifth taken. `radius` below 1 gives the pixel back.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    on: bool,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let on = self.on;
        field::window::run(io, |[x, y], colours, [w, h]| {
            if !on {
                return field::clamped_at(colours, [x, y], [0, 0], [w, h]);
            }
            field::window::sorted(colours, [w.into(), h.into()], x.into(), y.into()).map(|v| v[4])
        });
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("filtered").carries("colour")],
        knobs: vec![KnobDecl {
            name: "radius",
            default: 1.0,
            doc: "the window's reach in pixels: 1 (or more) the 3x3 window, 0 (or less than 1) the pixel alone, given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("median_of", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "denoising")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the median filter on one image, each channel's nine window values sorted, the fifth taken.",
            mr_core::node_maker(|k| Box::new(Node { on: k.get("radius") >= 1.0 })),
        )
    }
}
