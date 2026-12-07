//! The reference of the bilateral filter on one finished image, written another way than the
//! technique: each pixel's window of `2 radius + 1` pixels a side gathered by indices clamped in
//! i64 (`field::window::square`; one past the colours' end black), each neighbour's weight
//! from the same stated rule taken by a table, the tent `(r + 1 - |dx|)(r + 1 - |dy|)` times
//! 16, 8, 4, 2, 1 by the whole number of `falloff`s in the two whole luma levels' difference
//! (`field::level`) and 0 past them, and the mean found by exact f64 expansions of the sum
//! (`field::mean::rounded`), rounded once. `radius` 0 gives the pixel back.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    r: i64,
    f: u32,
}

/// The range weights by the number of falloffs in the levels' difference; 0 past the table.
const HALVING: [i32; 5] = [16, 8, 4, 2, 1];

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (r, f) = (self.r, self.f);
        field::window::run(io, |[x, y], colours, [w, h]| {
            let near = field::window::square(colours, [w.into(), h.into()], x.into(), y.into(), r);
            let side = 2 * r + 1;
            let here = near[near.len() / 2];
            if r == 0 {
                return here;
            }
            let tent = |t: i64| r + 1 - t.abs();
            let weights: Vec<i32> = near
                .iter()
                .enumerate()
                .map(|(t, &c)| {
                    let (dx, dy) = (t as i64 % side - r, t as i64 / side - r);
                    let apart = field::level(c).abs_diff(field::level(here)) / f;
                    (tent(dx) * tent(dy)) as i32 * HALVING.get(apart as usize).copied().unwrap_or(0)
                })
                .collect();
            [0, 1, 2].map(|k| {
                let v: Vec<(f32, i32)> = near.iter().zip(&weights).map(|(c, &w)| (c[k], w)).collect();
                field::mean::rounded(&v)
            })
        });
    }
}

const KNOBS: [KnobDecl; 2] = [
    KnobDecl {
        name: "radius",
        default: 2.0,
        doc: "how far the window reaches from the pixel, 0 to 4 (its whole part, clamped); 0 the input given back as it is",
        modes: &[],
        range: None,
    },
    KnobDecl {
        name: "falloff",
        default: 8.0,
        doc: "the levels of luma (of 255) over which a neighbour's weight halves, 1 to 255 (its whole part, clamped); from five times it on a neighbour counts nothing",
        modes: &[],
        range: None,
    },
];

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("filtered").carries("colour")],
        knobs: KNOBS.to_vec(),
        functions: vec![field::window::function("filtered", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "smoothing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the bilateral filter, each window's weights by the tent and a halving table, the mean by exact f64 expansions.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    r: field::window::whole(k.get("radius"), 0, 4).into(),
                    f: field::window::whole(k.get("falloff"), 1, 255),
                })
            }),
        )
    }
}
