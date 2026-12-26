//! The reference of resampling by the mean over an area: with a picture `w` wide brought to one
//! `W` wide, both are laid over a line of `w W` units, pixel `i` of the picture on `i W` to
//! `(i + 1) W` and pixel `x` of the new one on `x w` to `(x + 1) w`; what they share is the weight
//! of the one in the other, along each side, and the weights of the two sides multiply. The mean is
//! the exact sum of the weighted colours over the weights' sum, rounded once
//! ([`rounded`](field::mean::rounded)). A picture of no pixels gives black.
mod known;

use crate::edges::{camera_data::View, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

struct Node;

/// The pixels of a side of `from` that pixel `x` of one of `to` shares some of, each with how much.
fn shared(x: u32, from: u32, to: u32) -> Vec<(usize, i32)> {
    let [x, from, to] = [x, from, to].map(i64::from);
    let of = |i: i64| ((i + 1) * to).min((x + 1) * from) - (i * to).max(x * from);
    (0..from).map(|i| (i as usize, of(i) as i32)).filter(|&(_, w)| w > 0).collect()
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let from = *io.input::<View>(1);
        field::window::run(self, io, |_, px, size, colours| {
            let (columns, rows) = (shared(px[0], from.w, size[0]), shared(px[1], from.h, size[1]));
            Rgb([0, 1, 2].map(|k| {
                let at = |i: usize, j: usize| field::any(&colours.values, j * from.w as usize + i)[k];
                let all: Vec<(f32, i32)> = rows.iter().flat_map(|&(j, v)| columns.iter().map(move |&(i, w)| (at(i, j), v * w))).collect();
                field::mean::rounded(&all)
            }))
        });
    }
}

pub type Is<'s> = crate::nodes::resampled::Resampled<'s>;

pub fn component() -> Component {
    Component {
        inputs: crate::nodes::resampled::inputs(),
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        functions: vec![crate::nodes::resampled::function("mean", vec!["scalar"])],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each pixel the mean of the picture over the area it covers, the exact sum rounded once.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
