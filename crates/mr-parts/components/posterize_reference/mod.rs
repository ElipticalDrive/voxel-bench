//! The reference of posterizing one finished image, written another way than the technique:
//! the levels are stated first, k / (levels - 1) for k = 0 ..= levels - 1, each divided in f64
//! and rounded to f32, and each channel takes the level nearest to it by searching them all,
//! its distance to each measured in f64; of two equally near the upper. 256 levels give the
//! input back.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io, KnobDecl};

struct Node {
    /// The levels, lowest first; none for the input given back.
    levels: Vec<f32>,
}

/// The levels of the knob `levels` read as the WGSL reads it (an f32), its whole part within
/// 2 ..= 256; none at 256.
fn levels(knob: f64) -> Vec<f32> {
    let count = (knob as f32).floor().clamp(2.0, 256.0) as u32;
    if count == 256 {
        return vec![];
    }
    let n = (count - 1) as f64;
    (0..count).map(|k| (k as f64 / n) as f32).collect()
}

/// The level of `levels` nearest to `c`, the upper of two equally near.
fn nearest(levels: &[f32], c: f32) -> f32 {
    let mut best = levels[0];
    for &v in levels {
        if (c as f64 - v as f64).abs() <= (c as f64 - best as f64).abs() {
            best = v;
        }
    }
    best
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let w = io.extent[0];
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| {
            let c = colours.values[(y * w + x) as usize];
            if self.levels.is_empty() { c } else { c.map(|c| nearest(&self.levels, c)) }
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("posterized").carries("colour")],
        knobs: vec![KnobDecl {
            name: "levels",
            default: 5.0,
            doc: "how many levels each channel keeps, evenly spaced from 0 to 1, 2 to 256 (its whole part, clamped); 256 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("posterized", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "posterizing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: posterizing, each channel the nearest of the stated levels, found by searching them all.",
            mr_core::node_maker(|k| Box::new(Node { levels: levels(k.get("levels")) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::levels;

    /// Each level, divided in f64 and rounded to f32, is the f32 nearest k / n (no double
    /// rounding lands otherwise for these small quotients), as the technique's are.
    #[test]
    fn the_stated_levels_are_the_nearest_floats() {
        for count in 2..256u32 {
            let n = count - 1;
            let want: Vec<f32> = (0..count).map(|k| k as f32 / n as f32).collect();
            assert_eq!(levels(count as f64), want, "{count} levels");
        }
        assert!(levels(256.0).is_empty() && levels(1e9).is_empty());
        assert_eq!(levels(-3.0), [0.0, 1.0]);
    }
}
