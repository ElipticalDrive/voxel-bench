//! The reference of blooms: each channel's brightness above the knob `threshold`,
//! max(c - t, 0), blurred in two passes in f64, first along rows, then along columns, by the
//! kernel (1, 4, 6, 4, 1) / 16, a pixel beyond the frame's edge taken as the edge's own, added
//! back to the colour and rounded to f32 once. A pixel past the colours' end is black.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

const KERNEL: [f64; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];

struct Node {
    threshold: f64,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let near = |p: i64, n: u32| p.clamp(0, n as i64 - 1) as u32;
        let at = |x: u32, y: u32| colours.values.get((y * w + x) as usize).copied().unwrap_or_default();
        let bright = |x: u32, y: u32| at(x, y).map(|c| (c as f64 - self.threshold).max(0.0));
        // The first pass, along rows, over every row of the frame.
        let mut rows = vec![[0.0_f64; 3]; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                for (i, k) in KERNEL.iter().enumerate() {
                    let b = bright(near(x as i64 + i as i64 - 2, w), y);
                    let r = &mut rows[(y * w + x) as usize];
                    *r = [0, 1, 2].map(|c| r[c] + k * b[c] / 16.0);
                }
            }
        }
        // The second, along columns, over the rows asked.
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let mut sum = [0.0_f64; 3];
                for (j, k) in KERNEL.iter().enumerate() {
                    let r = rows[(near(y as i64 + j as i64 - 2, h) * w + x) as usize];
                    sum = [0, 1, 2].map(|c| sum[c] + k * r[c] / 16.0);
                }
                let c = at(x, y);
                values.push([0, 1, 2].map(|k| (c[k] as f64 + sum[k]) as f32));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("bloomed").carries("colour")],
        knobs: vec![KnobDecl { name: "threshold", default: 1.0, doc: "the brightness above which a channel blooms", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("bloomed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "glow")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: brightness above threshold blurred by (1, 4, 6, 4, 1) / 16 in two passes, added back, in f64.",
            mr_core::node_maker(|k| Box::new(Node { threshold: k.get("threshold") })),
        )
    }
}
