//! The reference of the binomial blur on one finished image, adding in another order than the
//! technique: per channel, each row of a pixel's 3x3 window (a pixel beyond the frame's edge the
//! edge's own, one past the colours' end black) summed as a + 2 b + c, then the rows as
//! r0 + 2 r1 + r2, divided by 16, all in f64 (exact for colours of like sizes) and rounded once
//! to f32; mixed with the pixel by `strength` in f32 as (1 - s) c + s b. `strength` 0 gives the pixel back.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    s: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let s = self.s;
        field::window::run(io, |[x, y], colours, [w, h]| {
            let r = field::window::rows(colours, [w.into(), h.into()], x.into(), y.into());
            let c = r[1][1];
            if s == 0.0 {
                return c;
            }
            [0, 1, 2].map(|k| {
                let row = |j: usize| f64::from(r[j][0][k]) + 2.0 * f64::from(r[j][1][k]) + f64::from(r[j][2][k]);
                let b = ((row(0) + 2.0 * row(1) + row(2)) / 16.0) as f32;
                (1.0 - s) * c[k] + s * b
            })
        });
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blurred").carries("colour")],
        knobs: vec![KnobDecl {
            name: "strength",
            default: 1.0,
            doc: "the share of the blur, 0 to 1 (clamped): 1 the blur alone, between a mix of it and the pixel, 0 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("blurred", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "blurring")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the binomial blur on one image, each window row summed 1 2 1, the rows 1 2 1, over 16.",
            mr_core::node_maker(|k| Box::new(Node { s: k.get("strength").clamp(0.0, 1.0) as f32 })),
        )
    }
}
