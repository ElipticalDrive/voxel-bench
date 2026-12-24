//! The reference of the radial (zoom) blur on one finished image: per channel the mean of
//! `samples` pixels on the line from the pixel towards the centre, found another way
//! (`field::radial::reference`: each offset `d s i / (n - 1)` in f64 rounded half away from 0,
//! the indices clamped in i64, one past the colours' end black, the mean by exact f64
//! expansions, correctly rounded). The knobs are read as the technique reads them.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use field::radial::Radial;
use mr_core::{Component, DynNode, Io};

struct Node {
    knobs: Radial,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let r = &self.knobs;
        field::window::run(io, |[x, y], colours, [w, h]| {
            field::radial::reference(colours, [w.into(), h.into()], x.into(), y.into(), r)
        });
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: field::radial::KNOBS.to_vec(),
        functions: vec![field::window::function("blurred", &camera_data::PIXELS, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "zooming")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the radial blur on one image, the samples' places in f64 and their mean by exact expansions.",
            mr_core::node_maker(|k| Box::new(Node { knobs: Radial::of(k) })),
        )
    }
}
