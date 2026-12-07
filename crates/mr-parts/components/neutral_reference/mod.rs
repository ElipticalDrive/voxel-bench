//! The reference of the Khronos PBR Neutral tone mapper over a field of colour: each channel
//! (negative ones taken as 0) times `exposure` (as the technique reads it, an f32), the
//! smallest channel's offset (x - 6.25 x² below 0.08, else 0.04) taken off, a peak from 0.76 on
//! compressed to 1 - 0.0576 / (peak + 0.24 - 0.76), the colour scaled to it and mixed towards
//! it by 1 - 1 / (0.15 (peak - new peak) + 1); worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node {
    exposure: f64,
}

impl Node {
    fn neutral(&self, c: Rgb) -> Rgb {
        let c = c.map(|v| (v as f64).max(0.0) * self.exposure);
        let x = c.iter().copied().fold(f64::INFINITY, f64::min);
        let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
        let c = c.map(|v| v - offset);
        let peak = c.iter().copied().fold(0.0, f64::max);
        if peak < 0.76 {
            return c.map(|v| v as f32);
        }
        let top = 1.0 - 0.0576 / (peak + 0.24 - 0.76);
        let g = 1.0 - 1.0 / (0.15 * (peak - top) + 1.0);
        c.map(|v| (v * top / peak * (1.0 - g) + top * g) as f32)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| self.neutral(*c));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: field::exposure::NEUTRAL.to_vec(),
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "neutral")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: Khronos PBR Neutral, its offset, compression and desaturation in f64.",
            mr_core::node_maker(|k| Box::new(Node { exposure: k.get("exposure") as f32 as f64 })),
        )
    }
}
