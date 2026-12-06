//! The reference of FXAA's antialiasing on one finished image, worked in f64 over the frame's
//! lumas (0.299 r + 0.587 g + 0.114 b) computed once, a pixel beyond the frame's edge the edge's
//! own and one past the colours' end black. A pixel whose luma range over itself and its four
//! neighbours is at most max(`floor`, `contrast` · (|max| + |min|)) stays. Otherwise its edge
//! runs along the rows where the 3x3 window's second differences across them (the middle column
//! twice) are at least those along them, along the columns otherwise; its side is the neighbour
//! across it with the larger luma step, and `mean` the mean of their lumas. Followed both ways
//! up to `search` pixels, the edge ends where the mean of the lumas on its two sides differs
//! from `mean` by at least a quarter of that step (at `search` pixels when it does not). Where
//! the nearer end's difference has the other sign than the pixel's luma minus `mean`, the pixel
//! is blended toward its side's neighbour by 1/2 - d / (d1 + d2), d the nearer end's distance;
//! the result is rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    contrast: f64,
    floor: f64,
    search: i64,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `w` x `h` from the frame's `lumas`.
    fn pixel(&self, colours: &[Rgb], lumas: &[f64], [w, h]: [i64; 2], x: i64, y: i64) -> [f64; 3] {
        let index = |x: i64, y: i64| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        let colour = |x: i64, y: i64| colours.get(index(x, y)).copied().unwrap_or_default().map(f64::from);
        let l = |x: i64, y: i64| lumas[index(x, y)];
        let c = colour(x, y);
        let cross = [l(x, y), l(x, y - 1), l(x, y + 1), l(x - 1, y), l(x + 1, y)];
        let hi = cross.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lo = cross.iter().copied().fold(f64::INFINITY, f64::min);
        if self.search == 0 || hi - lo <= self.floor.max(self.contrast * (hi.abs() + lo.abs())) {
            return c;
        }
        // The rows' measure (second differences down the three columns, the middle twice)
        // minus the columns' (across the three rows), as one sum over the nine lumas with their
        // combined coefficients (0 or a power of two) in one order, so that where the two are
        // equal in real numbers it is exactly 0: m a peak over both pairs and all four outer
        // lines bending upward make every coefficient 0.
        let (nw, n, ne) = (l(x - 1, y - 1), l(x, y - 1), l(x + 1, y - 1));
        let (w, m, e) = (l(x - 1, y), l(x, y), l(x + 1, y));
        let (sw, s, se) = (l(x - 1, y + 1), l(x, y + 1), l(x + 1, y + 1));
        let sign = |v: f64| if v >= 0.0 { 1.0 } else { -1.0 };
        let (a1, a2) = (sign(nw + sw - 2.0 * w), sign(n + s - 2.0 * m));
        let (a3, b1) = (sign(ne + se - 2.0 * e), sign(nw + ne - 2.0 * n));
        let (b2, b3) = (sign(w + e - 2.0 * m), sign(sw + se - 2.0 * s));
        let rows_less_columns = (a1 - b1) * nw + (a3 - b1) * ne + (a1 - b3) * sw + (a3 - b3) * se
            + 2.0 * (a2 + b1) * n + 2.0 * (a2 + b3) * s - 2.0 * (a1 + b2) * w - 2.0 * (a3 + b2) * e
            + 4.0 * (b2 - a2) * m;
        let ((ax, ay), (cx, cy)) = if rows_less_columns >= 0.0 { ((1, 0), (0, 1)) } else { ((0, 1), (1, 0)) };
        let (g1, g2) = (l(x - cx, y - cy) - m, l(x + cx, y + cy) - m);
        let side = if g1.abs() >= g2.abs() { -1 } else { 1 };
        let (sx, sy) = (side * cx, side * cy);
        let mean = (l(x + sx, y + sy) + m) / 2.0;
        let step = g1.abs().max(g2.abs()) / 4.0;
        let end = |way: i64| {
            let mut last = (self.search, 0.0);
            for i in 1..=self.search {
                let (px, py) = (x + way * i * ax, y + way * i * ay);
                let v = (l(px, py) + l(px + sx, py + sy)) / 2.0 - mean;
                last = (i, v);
                if v.abs() >= step {
                    break;
                }
            }
            last
        };
        let ((d1, v1), (d2, v2)) = (end(-1), end(1));
        let (d, v) = if d1 < d2 { (d1, v1) } else { (d2, v2) };
        if (v < 0.0) == (m < mean) {
            return c;
        }
        let o = 0.5 - d as f64 / (d1 + d2) as f64;
        let s = colour(x + sx, y + sy);
        [0, 1, 2].map(|k| c[k] + o * (s[k] - c[k]))
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let colour = |i: u32| colours.values.get(i as usize).copied().unwrap_or_default().map(f64::from);
        let lumas: Vec<f64> = (0..w * h).map(colour).map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).collect();
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let c = self.pixel(&colours.values, &lumas, [w as i64, h as i64], x as i64, y as i64);
                values.push(c.map(|c| c as f32));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: vec![
            KnobDecl {
                name: "contrast",
                default: 0.125,
                doc: "the relative edge threshold, 0 to 1: a pixel is smoothed where its luma range exceeds contrast · (|max| + |min|) (1: none)",
                ..Default::default()
            },
            KnobDecl {
                name: "floor",
                default: 0.03125,
                doc: "the absolute edge threshold, 0 and up: a pixel is smoothed where its luma range exceeds it too (0: no floor)",
                ..Default::default()
            },
            KnobDecl {
                name: "search",
                default: 8.0,
                doc: "how many pixels each way the edge's ends are looked for, 0 to 64 (0: none smoothed)",
                ..Default::default()
            },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "antialiasing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: FXAA's antialiasing on one image, its lumas, thresholds, edge search and blend in f64.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    contrast: k.get("contrast"),
                    floor: k.get("floor"),
                    search: k.get("search").clamp(0.0, 64.0) as i64,
                })
            }),
        )
    }
}

