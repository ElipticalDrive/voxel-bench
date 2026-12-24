//! The reference of dilation and erosion on one finished image: per channel, the nine values of
//! a pixel's 3x3 window (a pixel beyond the frame's edge the edge's own, one past the colours'
//! end black) sorted, the last taken where `grow` is above 0, the first where it is below. `grow`
//! 0 gives the pixel back.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

struct Node {
    grow: f64,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let grow = self.grow;
        field::window::run(io, |[x, y], colours, [w, h]| {
            let sorted = field::window::sorted(colours, [w.into(), h.into()], x.into(), y.into());
            match grow {
                g if g > 0.0 => Rgb(sorted.map(|v| v[8])),
                g if g < 0.0 => Rgb(sorted.map(|v| v[0])),
                _ => field::clamped_at(colours, [x, y], [0, 0], [w, h]),
            }
        });
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::GROW.to_vec(),
        functions: vec![field::window::function("morphed", &camera_data::PIXELS, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "dilation")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: dilation or erosion on one image, each channel's nine window values sorted, the last or the first taken.",
            mr_core::node_maker(|k| Box::new(Node { grow: k.get("grow") })),
        )
    }
}
