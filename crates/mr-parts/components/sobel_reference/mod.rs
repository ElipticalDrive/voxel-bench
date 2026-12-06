//! The reference of the dark outlines on one finished image, adding in another order than the
//! technique: the whole frame's lumas (`field::luma`, one past the colours' end black) first,
//! then Sobel's sums taken apart: gx the difference of the columns either side, each smoothed
//! as (up + down) + 2 mid, and gy the difference of the rows below and above, each smoothed as
//! (left + right) + 2 mid, all at indices clamped to the frame, in f32; the pixel darkened to
//! c · (1 - `strength` · min(|gx| + |gy|, 1)). `strength` 0 gives the pixel back.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    strength: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent.map(i64::from);
        let colour = |x: i64, y: i64| {
            let i = (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
            colours.values.get(i).copied().unwrap_or_default()
        };
        let lumas: Vec<f32> = (0..w * h).map(|i| field::luma(colour(i % w, i / w))).collect();
        let l = |x: i64, y: i64| lumas[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        let column = |x: i64, y: i64| (l(x, y - 1) + l(x, y + 1)) + 2.0 * l(x, y);
        let row = |x: i64, y: i64| (l(x - 1, y) + l(x + 1, y)) + 2.0 * l(x, y);
        let s = self.strength;
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| {
            let (x, y) = (i64::from(x), i64::from(y));
            let c = colour(x, y);
            if s == 0.0 {
                return c;
            }
            let gx = column(x + 1, y) - column(x - 1, y);
            let gy = row(x, y + 1) - row(x, y - 1);
            let keep = 1.0 - s * (gx.abs() + gy.abs()).min(1.0);
            c.map(|v| v * keep)
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("outlined").carries("colour")],
        knobs: vec![KnobDecl {
            name: "strength",
            default: 1.0,
            doc: "how dark an edge is drawn, 0 to 1: a pixel kept at 1 - strength · min(|gx| + |gy|, 1) of itself (0: unchanged; 1: black where the measure reaches 1)",
            ..Default::default()
        }],
        functions: vec![field::window::function("outlined", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "outlining")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: dark outlines by Sobel's sums taken apart, each column or row smoothed first, over the whole frame's lumas.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength").clamp(0.0, 1.0) as f32 })),
        )
    }
}
