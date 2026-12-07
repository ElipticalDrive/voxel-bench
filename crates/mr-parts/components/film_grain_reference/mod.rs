//! The reference of film grain on one finished image, written another way than the technique:
//! the frame's plane of offsets is made first, each pixel's (h - 2048) / 4096 from the upper 12
//! bits h of [`random::hash3`] of the seed, its column and row and the frame's number read from
//! the view, then applied: each channel
//! plus strength times its pixel's offset in f64 (exact there), rounded to f32 once, held at 0
//! from below. Strength 0 gives the input back.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data::{self, View}, field};
use crate::image::Rgb;
use crate::random;
use mr_core::{Component, DynNode, FnDecl, Io, KnobDecl};

struct Node {
    /// The strength in 4096ths, 0 ..= 4096.
    steps: u32,
    seed: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let frame = io.input::<View>(1).frame as i32;
        let [w, h] = io.extent;
        let plane: Vec<f64> = (0..w * h)
            .map(|i| {
                let word = random::hash3(self.seed, (i % w) as i32, (i / w) as i32, frame);
                ((word >> 20) as f64 - 2048.0) / 4096.0
            })
            .collect();
        let s = self.steps as f64 / 4096.0;
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| {
            let i = (y * w + x) as usize;
            let c = colours.values[i];
            if self.steps == 0 { c } else { c.map(|c| ((c as f64 + s * plane[i]) as f32).max(0.0)) }
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view").reads(camera_data::FRAME)],
        outputs: vec![field::port::<Rgb>("grained").carries("colour")],
        knobs: vec![
            KnobDecl {
                name: "strength",
                default: 0.1,
                doc: "how far the grain moves a pixel's channels, 0 to 1 (whole 4096ths, taken down): each moved by strength times a number from -1/2 to 1/2; 0 the input given back as it is",
                ..Default::default()
            },
            KnobDecl {
                name: "seed",
                default: 0.0,
                doc: "which grain, 0 to 16777216 (its whole part, clamped): the seed of the hash of each pixel's column and row",
                ..Default::default()
            },
        ],
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::also_whole(field::map::function("grained", camera_data::pixels), 1) }],
        meta: &[("is", "reference"), ("effect", "grain")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: film grain, the frame's plane of offsets hashed with its number made first, then each channel moved by strength times its pixel's.",
            mr_core::node_maker(|k| {
                let steps = ((k.get("strength") as f32).clamp(0.0, 1.0) * 4096.0).floor() as u32;
                let seed = (k.get("seed") as f32).floor().clamp(0.0, 16777216.0) as u32;
                Box::new(Node { steps, seed })
            }),
        )
    }
}
