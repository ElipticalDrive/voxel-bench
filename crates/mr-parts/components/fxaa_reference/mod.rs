//! The reference of FXAA's antialiasing on one finished image, over the frame's lumas
//! (0.299 r + 0.587 g + 0.114 b) held exactly ([`exactly`]), and so every number made of them:
//! each comparison is that of the real numbers, a tie falling as stated here. A pixel beyond the
//! frame's edge is the edge's own, one past the colours' end black. A pixel whose luma range over
//! itself and its four neighbours is at most max(`floor`, `contrast` · (|max| + |min|)) stays. Otherwise its edge
//! runs along the rows where the 3x3 window's second differences across them (the middle column
//! twice) are at least those along them, along the columns otherwise; its side is the neighbour
//! across it with the larger luma step, and `mean` the mean of their lumas. Followed both ways
//! up to `search` pixels, the edge ends where the mean of the lumas on its two sides differs
//! from `mean` by at least a quarter of that step (at `search` pixels when it does not). Where
//! the nearer end's difference has the other sign than the pixel's luma minus `mean`, the pixel
//! is blended toward its side's neighbour by 1/2 - d / (d1 + d2), d the nearer end's distance,
//! worked in f64 and rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, exactly::{self, Exactly}},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    contrast: f64,
    /// In thousandths, as the lumas are.
    floor: Exactly,
    search: i64,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `w` x `h` from the frame's `lumas`.
    fn pixel(&self, colours: &[Rgb], lumas: &[Exactly], [w, h]: [i64; 2], x: i64, y: i64) -> [f64; 3] {
        let index = |x: i64, y: i64| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        let colour = |x: i64, y: i64| field::any(colours, index(x, y)).map(f64::from);
        let l = |x: i64, y: i64| &lumas[index(x, y)];
        let c = colour(x, y);
        let cross = [l(x, y), l(x, y - 1), l(x, y + 1), l(x - 1, y), l(x + 1, y)];
        let (hi, lo) = cross[1..].iter().fold((cross[0], cross[0]), |(hi, lo), &v| (hi.max(v), lo.min(v)));
        let range = hi - lo;
        if self.search == 0 || range <= self.floor || range <= (&hi.abs() + &lo.abs()).times(self.contrast) {
            return c;
        }
        // The rows' measure: the second differences down the three columns, the middle twice;
        // the columns': those across the three rows.
        let (nw, n, ne) = (l(x - 1, y - 1), l(x, y - 1), l(x + 1, y - 1));
        let (w, m, e) = (l(x - 1, y), l(x, y), l(x + 1, y));
        let (sw, s, se) = (l(x - 1, y + 1), l(x, y + 1), l(x + 1, y + 1));
        let bend = |a: &Exactly, b: &Exactly, middle: &Exactly| (&(a + b) - &middle.times(2.0)).abs();
        let measure = |a: Exactly, middle: Exactly, b: Exactly| &(&a + &middle.times(2.0)) + &b;
        let rows = measure(bend(nw, sw, w), bend(n, s, m), bend(ne, se, e))
            >= measure(bend(nw, ne, n), bend(w, e, m), bend(sw, se, s));
        let ((ax, ay), (cx, cy)) = if rows { ((1, 0), (0, 1)) } else { ((0, 1), (1, 0)) };
        let (g1, g2) = ((l(x - cx, y - cy) - m).abs(), (l(x + cx, y + cy) - m).abs());
        let side = if g1 >= g2 { -1 } else { 1 };
        let (sx, sy) = (side * cx, side * cy);
        let mean = (l(x + sx, y + sy) + m).times(0.5);
        let step = g1.max(g2).times(0.25);
        let end = |way: i64| {
            let mut last = (self.search, Exactly::default());
            for i in 1..=self.search {
                let (px, py) = (x + way * i * ax, y + way * i * ay);
                let v = &(l(px, py) + l(px + sx, py + sy)).times(0.5) - &mean;
                let ends = v.abs() >= step;
                last = (i, v);
                if ends {
                    break;
                }
            }
            last
        };
        let ((d1, v1), (d2, v2)) = (end(-1), end(1));
        let (d, v) = if d1 < d2 { (d1, v1) } else { (d2, v2) };
        if v.is_negative() == (*m < mean) {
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
        let lumas: Vec<Exactly> = (0..w * h).map(|i| exactly::luma(field::any(&colours.values, i as usize))).collect();
        let out = Field::from_fn(io, |[x, y]| {
            let c = self.pixel(&colours.values, &lumas, [w as i64, h as i64], x as i64, y as i64);
            Rgb(c.map(|c| c as f32))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::EDGE_SEARCH.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference"), ("effect", "antialiasing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: FXAA's antialiasing on one image, its lumas, thresholds, edge search exact, the blend in f64.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    contrast: k.get("contrast"),
                    floor: Exactly::from(k.get("floor")).times(1000.0),
                    search: (k.get("search") as i64).min(64),
                })
            }),
        )
    }
}

