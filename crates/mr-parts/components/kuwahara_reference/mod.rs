//! The reference of Kuwahara's smoothing on one finished image, written another way than the
//! technique: the frame is padded by the radius on every side (each padding pixel its nearest
//! edge pixel's, one past the colours' end black), summed-area tables of the padded frame are
//! made (the luma levels and their squares in i64, the channels in f64), and each pixel's four
//! windows are read from them by their corners; the least `n Σl² - (Σl)²` wins, the first on a
//! tie, and its channels' f64 sums are divided by `n` and rounded to f32.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    r: usize,
}

/// The radius `n` read as the WGSL reads it (an f32), its whole part, within 0 ..= 8.
fn radius(n: f64) -> usize {
    (n as f32).clamp(0.0, 8.0) as usize
}

/// A summed-area table of `w` x `h` values: entry (x, y) the sum of those left of x and above y.
fn table<T: Copy + Default + std::ops::Add<Output = T> + std::ops::Sub<Output = T>>(
    values: &[T],
    w: usize,
    h: usize,
) -> Vec<T> {
    let mut s = vec![T::default(); (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            let up = s[y * (w + 1) + x + 1] + s[(y + 1) * (w + 1) + x] - s[y * (w + 1) + x];
            s[(y + 1) * (w + 1) + x + 1] = up + values[y * w + x];
        }
    }
    s
}

/// The sum over the box of `side` x `side` values from (x, y) of a table `w` values wide.
fn boxed<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T>>(
    s: &[T],
    w: usize,
    [x, y]: [usize; 2],
    side: usize,
) -> T {
    let e = |x: usize, y: usize| s[y * (w + 1) + x];
    e(x + side, y + side) - e(x, y + side) - e(x + side, y) + e(x, y)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent.map(|v| v as usize);
        let (r, side) = (self.r, self.r + 1);
        let (pw, ph) = (w + 2 * r, h + 2 * r);
        let padded: Vec<Rgb> = (0..pw * ph)
            .map(|i| {
                let x = (i % pw).saturating_sub(r).min(w.max(1) - 1);
                let y = (i / pw).saturating_sub(r).min(h.max(1) - 1);
                colours.values.get(y * w + x).copied().unwrap_or_default()
            })
            .collect();
        let levels: Vec<i64> =
            padded.iter().map(|&c| (field::luma(c) * 255.0).floor().clamp(0.0, 255.0) as i64).collect();
        let l = table(&levels, pw, ph);
        let l2 = table(&levels.iter().map(|v| v * v).collect::<Vec<_>>(), pw, ph);
        let ch = [0, 1, 2].map(|k| table(&padded.iter().map(|c| f64::from(c[k])).collect::<Vec<_>>(), pw, ph));
        let n = (side * side) as i64;
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| {
            let (x, y) = (x as usize, y as usize);
            let corners = [[x, y], [x + r, y], [x, y + r], [x + r, y + r]];
            let spread = |c: [usize; 2]| {
                let s = boxed(&l, pw, c, side);
                n * boxed(&l2, pw, c, side) - s * s
            };
            let mut best = corners[0];
            for &c in &corners[1..] {
                if spread(c) < spread(best) {
                    best = c;
                }
            }
            ch.each_ref().map(|t| (boxed(t, pw, best, side) / n as f64) as f32)
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: vec![KnobDecl {
            name: "radius",
            default: 3.0,
            doc: "how far each quadrant window reaches from the pixel, 0 to 8 (its whole part, clamped); 0 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("smoothed", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "painting")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: Kuwahara's smoothing, the four windows read from summed-area tables of the padded frame, the least varying one's f64 mean.",
            mr_core::node_maker(|k| Box::new(Node { r: radius(k.get("radius")) })),
        )
    }
}
