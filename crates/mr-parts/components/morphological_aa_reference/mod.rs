//! The reference of morphological antialiasing on one finished image (plain MLAA), its areas
//! from the geometry of each edge's line. Two neighbouring pixels of the frame lie across an
//! edge where [`field::across`] says so (their f32 lumas differ by more than `threshold`: the
//! technique's own edges, so the two agree on every edge); nothing lies across the frame's
//! border. For each side of a pixel holding an edge (left, right, up, down) the run of that
//! edge along the side's line is walked up to r pixels each way (r the knob's whole part held
//! to 0 ..= 8); an end met within r carries the shape's height there: half a pixel into the
//! pixel's own side where only the crossing edge on its side of the line is there, half a
//! pixel into the far side where only the far one is, else none; an end not met has none. The
//! line is drawn as points along the run (0 at its start, n at its end, the pixel's span
//! a ..= a + 1): from each end of a height to height 0 at the run's middle where both ends
//! have a height, else to the other end; its area on the pixel's side over the pixel's span is
//! integrated piece by piece in f64 (a piece crossing 0 cut at its root) and, being a whole
//! number of 1 / (8 n), taken as that whole number. The side of the largest area (compared as
//! whole numbers over their own 8 n; the first in the order above on a tie) gives the output:
//! per channel the mean of the pixel weighted 8 n - k and its neighbour across weighted k,
//! exact by f64 expansions and rounded once ([`field::mean::rounded`]); no area: the pixel
//! weighted 8 alone. With `blend` full every side's area, times 4096, is rounded in f64 to a
//! whole weight w, and the output is the mean of the pixel weighted 4096 - Σ w (0 where Σ w
//! passes 4096) and each neighbour across a side of an area weighted its w, exact by f64
//! expansions and rounded once. Equal to the technique on every value.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    threshold: f32,
    /// How far the runs are walked each way.
    reach: i64,
    /// The knob `blend` in its mode full.
    full: bool,
}

/// The area above 0 of the straight piece from `(x0, y0)` to `(x1, y1)` (x0 < x1) within
/// `lo ..= hi`.
fn above(p: (f64, f64), q: (f64, f64), lo: f64, hi: f64) -> f64 {
    let (a, b) = (p.0.max(lo), q.0.min(hi));
    if b <= a {
        return 0.0;
    }
    let y = |x: f64| p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0);
    let (ya, yb) = (y(a), y(b));
    if ya >= 0.0 && yb >= 0.0 {
        (b - a) * (ya + yb) / 2.0
    } else if ya <= 0.0 && yb <= 0.0 {
        0.0
    } else {
        let root = a + (b - a) * ya / (ya - yb);
        if ya > 0.0 { (root - a) * ya / 2.0 } else { (b - root) * yb / 2.0 }
    }
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `size` large.
    fn pixel(&self, colours: &[Rgb], size: [i64; 2], x: i64, y: i64) -> Rgb {
        let inside = |p: [i64; 2]| (0..size[0]).contains(&p[0]) && (0..size[1]).contains(&p[1]);
        let colour = |p: [i64; 2]| colours.get((p[1] * size[0] + p[0]) as usize).copied().unwrap_or_default();
        let edge = |p: [i64; 2], q: [i64; 2]| inside(p) && inside(q) && field::across(colour(p), colour(q), self.threshold);
        let c = colour([x, y]);
        let mut chosen = (0i64, 8i64, c);
        // The full blend's parts: each covered side's neighbour and its area in 4096ths.
        let mut parts: Vec<(Rgb, i32)> = vec![];
        for [dx, dy] in [[-1i64, 0], [1, 0], [0, -1], [0, 1]] {
            let ours = |j: i64| [x + j * dy.abs(), y + j * dx.abs()];
            let theirs = |j: i64| [ours(j)[0] + dx, ours(j)[1] + dy];
            if !edge(ours(0), theirs(0)) {
                continue;
            }
            // The pixels of the run beyond this one towards `w`, and the end's height.
            let walk = |w: i64| {
                let m = (1..=self.reach).take_while(|&j| edge(ours(w * j), theirs(w * j))).count() as i64;
                let height = if m == self.reach {
                    0.0
                } else {
                    let near = edge(ours(w * m), ours(w * (m + 1)));
                    let far = edge(theirs(w * m), theirs(w * (m + 1)));
                    (f64::from(u8::from(near)) - f64::from(u8::from(far))) / 2.0
                };
                (m, height)
            };
            let ((a, start), (b, end)) = (walk(-1), walk(1));
            let n = (a + b + 1) as f64;
            let line: Vec<(f64, f64)> = match (start != 0.0, end != 0.0) {
                (true, true) => vec![(0.0, start), (n / 2.0, 0.0), (n, end)],
                (true, false) => vec![(0.0, start), (n, 0.0)],
                (false, true) => vec![(0.0, 0.0), (n, end)],
                (false, false) => vec![],
            };
            let lo = a as f64;
            let area: f64 = line.windows(2).map(|s| above(s[0], s[1], lo, lo + 1.0)).sum();
            let whole = 8 * (a + b + 1);
            let k = (area * whole as f64).round() as i64;
            debug_assert!((area * whole as f64 - k as f64).abs() < 1e-9);
            if k * chosen.1 > chosen.0 * whole {
                chosen = (k, whole, colour(theirs(0)));
            }
            parts.push((colour(theirs(0)), (area * 4096.0).round() as i32));
        }
        if self.full {
            let sum: i32 = parts.iter().map(|p| p.1).sum();
            let mixed = |i: usize| {
                let own = std::iter::once((c[i], 4096.max(sum) - sum));
                let values: Vec<(f32, i32)> = own.chain(parts.iter().map(|p| (p.0[i], p.1))).collect();
                field::mean::rounded(&values)
            };
            return Rgb([0, 1, 2].map(mixed));
        }
        let (k, whole, o) = chosen;
        let mixed = |i: usize| field::mean::rounded(&[(c[i], (whole - k) as i32), (o[i], k as i32)]);
        Rgb([0, 1, 2].map(mixed))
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

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: crate::edges::field::knobs::RUNS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "morphological")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: morphological antialiasing on one image, each edge's line drawn from its run's end shapes and its area integrated in f64, the mix exact and rounded once.",
            mr_core::node_maker(|k| {
                let reach = i64::from(field::window::whole(k.get("reach"), 0, 8));
                Box::new(Node { threshold: k.get("threshold") as f32, reach, full: k.get("blend") != 0.0 })
            }),
        )
    }
}
