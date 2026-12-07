//! The reference of contrast-adaptive sharpening on one finished image, worked in f32 per
//! channel in the order written, each quotient, product and sum one correctly rounded
//! operation, a pixel beyond the frame's edge the edge's own and one past the colours' end black.
//! With c the pixel's value and n, s, w, e its four neighbours', min and max over the five, the
//! result is c + k · (c - ((n + s) + (w + e)) / 4) with k = `strength` · (|max| + |min| - `adapt` ·
//! (max - min)) / (|max| + |min|) (1 less `adapt` times the contrast, as one quotient: 0 exactly
//! at `adapt` 1 on a cross reaching 0), held within min and max (c where they are equal).
//! `strength` 0 gives the pixel back.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    strength: f32,
    adapt: f32,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `w` x `h`.
    fn pixel(&self, colours: &[Rgb], [w, h]: [i64; 2], x: i64, y: i64) -> Rgb {
        let index = |x: i64, y: i64| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        let colour = |x: i64, y: i64| colours.get(index(x, y)).copied().unwrap_or_default();
        let c = colour(x, y);
        if self.strength == 0.0 {
            return c;
        }
        let near = [colour(x, y - 1), colour(x, y + 1), colour(x - 1, y), colour(x + 1, y)];
        [0, 1, 2].map(|k| {
            let hi = near.iter().map(|v| v[k]).fold(c[k], f32::max);
            let lo = near.iter().map(|v| v[k]).fold(c[k], f32::min);
            if hi == lo {
                return c[k];
            }
            let sum = hi.abs() + lo.abs();
            let weight = self.strength * ((sum - self.adapt * (hi - lo)) / sum);
            let mean = ((near[0][k] + near[1][k]) + (near[2][k] + near[3][k])) / 4.0;
            (c[k] + weight * (c[k] - mean)).clamp(lo, hi)
        })
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let c = self.pixel(&colours.values, [w as i64, h as i64], x as i64, y as i64);
                values.push(c);
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("sharpened").carries("colour")],
        knobs: vec![
            KnobDecl {
                name: "strength",
                default: 0.5,
                doc: "how far a pixel is pushed from its neighbours' mean, 0 to 4, before it is held within its cross's range (0: unchanged)",
                ..Default::default()
            },
            KnobDecl {
                name: "adapt",
                default: 1.0,
                doc: "how much the push fades with the cross's contrast (max - min) / (|max| + |min|), 0 to 1: weighed by 1 - adapt · contrast (0: the same everywhere; 1: none at a contrast of 1, a cross reaching 0)",
                ..Default::default()
            },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("sharpened", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "sharpening")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: contrast-adaptive sharpening on one image, per channel in f32, each operation correctly rounded, held within the cross's range.",
            mr_core::node_maker(|k| {
                Box::new(Node { strength: k.get("strength").clamp(0.0, 4.0) as f32, adapt: k.get("adapt").clamp(0.0, 1.0) as f32 })
            }),
        )
    }
}
