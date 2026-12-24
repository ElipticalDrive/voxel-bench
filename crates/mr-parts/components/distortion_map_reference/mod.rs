//! The reference of the distortion map on one finished image, written another way than the
//! technique: one period of the triangle wave is tabled by its rational value (the numerator
//! `strength (2 |2 t - scale| - scale)`, its magnitude divided by the scale and its sign put
//! back), the frame's two offset planes are made from it (across: each row's value; down:
//! each column's), and then every pixel takes the colour at its place moved by both, the place
//! clamped to the frame in i64 (one past the colours' end black).
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

struct Node {
    strength: i64,
    scale: i64,
    phase: i64,
}

/// A knob (in steps of 1) read as the WGSL reads it (an f32), within `lo ..= hi`; 0 where it
/// is not a number.
fn knob(v: f64, lo: f32, hi: f32) -> i64 {
    let v = v as f32;
    if v.is_nan() { 0 } else { v.clamp(lo, hi) as i64 }
}

impl Node {
    /// One period of the ripple, at 0 .. scale.
    fn period(&self) -> Vec<i64> {
        let s = self.scale;
        (0..s)
            .map(|t| {
                let n = self.strength * (2 * (2 * t - s).abs() - s);
                n.signum() * (n.abs() / s)
            })
            .collect()
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent.map(i64::from);
        let table = self.period();
        let at = |v: i64| table[(v + self.phase).rem_euclid(self.scale) as usize];
        let across: Vec<i64> = (0..h).map(at).collect();
        let down: Vec<i64> = (0..w).map(at).collect();
        let out = field::Field::from_fn(io, |[x, y]| {
            let (x, y) = (i64::from(x), i64::from(y));
            let qx = (x + across[y as usize]).clamp(0, w - 1);
            let qy = (y + down[x as usize]).clamp(0, h - 1);
            field::any(&colours.values, (qy * w + qx) as usize)
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: field::knobs::RIPPLE.to_vec(),
        functions: vec![field::window::function("distorted", &camera_data::PIXELS, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "distortion")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: a distortion map, one period of the triangle ripple tabled, the frame's two offset planes made from it and applied.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    strength: knob(k.get("strength"), 0.0, 32.0),
                    scale: knob(k.get("scale"), 2.0, 1024.0),
                    phase: knob(k.get("phase"), -1048576.0, 1048576.0),
                })
            }),
        )
    }
}
