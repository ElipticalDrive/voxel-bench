//! The reference of directionally localised antialiasing on one finished image, its lumas
//! (0.299 r + 0.587 g + 0.114 b) worked in f64 over each pixel's 3 x 3 window
//! ([`field::window::square`]: a pixel beyond the frame's edge the edge's own, one past the
//! colours' end black). The second differences of the lumas along the row ((west + east) - 2
//! centre) and along the column ((north + south) - 2 centre), in size, in this order (in another
//! order f64 can turn a tie of the two that f32 keeps, as where a pixel's row and column hold
//! the same lumas in another arrangement): where the column's exceeds
//! `threshold` and is at least the row's, the pixel's row is its edge; where the row's exceeds
//! it and the column's, its column; else the pixel stays. Along the edge the window of reach r
//! (the knob's whole part held to 1 ..= 4) gives the 2 r + 1 pixels centred on it, their mean
//! per channel exact by f64 expansions and rounded once ([`field::mean::rounded`]), then the mean
//! of the pixel weighted 16384 - q and that mean weighted q, q = floor(16384 `strength` + 1/2)
//! (`strength` held to 0 ..= 1 in f32, as the knob is stated), rounded once again. Its loss
//! against an f32 technique: only the comparisons of the second differences, which rounding can
//! turn where the operands lie within rounding steps of each other.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    threshold: f64,
    /// The half length of the line along the edge.
    reach: i64,
    /// The line's weight of 16384.
    q: i32,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `size` large.
    fn pixel(&self, colours: &[Rgb], size: [i64; 2], x: i64, y: i64) -> Rgb {
        let luma = |c: &Rgb| {
            let [r, g, b] = c.map(f64::from);
            0.299 * r + 0.587 * g + 0.114 * b
        };
        let l: Vec<f64> = field::window::square(colours, size, x, y, 1).iter().map(luma).collect();
        let along_row = (l[3] + l[5] - 2.0 * l[4]).abs();
        let along_column = (l[1] + l[7] - 2.0 * l[4]).abs();
        let (r, n) = (self.reach as usize, 2 * self.reach as usize + 1);
        let window = field::window::square(colours, size, x, y, self.reach);
        let c = window[r * n + r];
        let line: Vec<Rgb> = if along_column > self.threshold && along_column >= along_row {
            window[r * n..(r + 1) * n].to_vec()
        } else if along_row > self.threshold && along_row > along_column {
            window.iter().skip(r).step_by(n).copied().collect()
        } else {
            return c;
        };
        let q = self.q;
        [0, 1, 2].map(|k| {
            let mean = field::mean::rounded(&line.iter().map(|p| (p[k], 1)).collect::<Vec<_>>());
            field::mean::rounded(&[(c[k], 16384 - q), (mean, q)])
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
                values.push(self.pixel(&colours.values, [w as i64, h as i64], x as i64, y as i64));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

/// The knobs, as the technique states them.
fn knobs() -> Vec<KnobDecl> {
    vec![
        KnobDecl {
            name: "threshold",
            default: 0.0625,
            doc: "the edge threshold, 0 and up: a pixel is blurred where the larger of its luma's high-passes along the row and along the column, |west + east - 2 centre| and |north + south - 2 centre|, exceeds this",
            ..Default::default()
        },
        KnobDecl {
            name: "reach",
            default: 2.0,
            doc: "the blur's half length r, 1 to 4 (its whole part, clamped): an edge pixel takes the mean of the 2 r + 1 pixels of its row (a horizontal edge) or column (a vertical one) centred on it",
            ..Default::default()
        },
        KnobDecl {
            name: "strength",
            default: 1.0,
            doc: "the blur's share of the output, 0 to 1 in whole 16384ths, the pixel the rest (0: unchanged; 1: the blur alone)",
            ..Default::default()
        },
    ]
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: knobs(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "directional")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: directionally localised antialiasing on one image, its lumas and second differences in f64, the line's mean and the mix each exact and rounded once.",
            mr_core::node_maker(|k| {
                let q = ((k.get("strength") as f32).clamp(0.0, 1.0) * 16384.0 + 0.5).floor() as i32;
                let reach = i64::from(field::window::whole(k.get("reach"), 1, 4));
                Box::new(Node { threshold: k.get("threshold"), reach, q })
            }),
        )
    }
}
