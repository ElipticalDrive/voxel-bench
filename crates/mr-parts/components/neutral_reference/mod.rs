//! The reference of the Khronos PBR Neutral tone mapper over a field of colour: each channel
//! (negative ones taken as 0) times `exposure`, the smallest channel's offset (x - 6.25 x²
//! below 0.08, else 0.04) taken off, a peak from 0.76 on compressed to 1 - 0.0576 / (peak +
//! 0.24 - 0.76), the colour scaled to it and mixed towards it by 1 - 1 / (0.15 (peak - new
//! peak) + 1). Its output, the contract, is worked in f32 in the order written (`exposure`
//! read as f32), each product, sum and quotient one correctly rounded operation, no product of
//! three factors (6.25 (x x)) and the scale taken once; beside it, its truth: the same worked
//! in f64 and rounded to f32 once.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node<const H: u32> {
    exposure: f64,
}

impl<const H: u32> Node<H> {
    fn colour<R: Real>(&self, c: &Rgb) -> Rgb {
        Rgb::at::<H>(self.unformed::<R>(c))
    }

    fn unformed<R: Real>(&self, c: &Rgb) -> mr_core::Vec3 {
        let zero = R::of(0.0);
        let c = c.map(|v| R::of(v as f64)).map(|v| if v > zero { v } else { zero } * R::of(self.exposure));
        let x = c[0].min(c[1].min(c[2]));
        let offset = if x < R::of(0.08) { x - R::of(6.25) * (x * x) } else { R::of(0.04) };
        let c = c.map(|v| v - offset);
        let peak = c[0].max(c[1].max(c[2]));
        if peak < R::of(0.76) {
            return c.map(R::f32);
        }
        let top = R::of(1.0) - R::of(0.0576) / (peak + R::of(0.24) - R::of(0.76));
        let s = top / peak;
        let g = R::of(1.0) - R::of(1.0) / (R::of(0.15) * (peak - top) + R::of(1.0));
        let (keep, grey) = (R::of(1.0) - g, top * g);
        let scale = s * keep;
        c.map(|v| (v * scale + grey).f32())
    }
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run_with_truth(io, |_, c: &Rgb| (self.colour::<f32>(c), self.colour::<f64>(c)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour"), field::port::<Rgb>("truth").carries("colour").truth_of("toned")],
        knobs: field::exposure::NEUTRAL.to_vec(),
        functions: vec![field::map::with_truth(FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) })],
        meta: &[("is", "reference"), ("effect", "neutral")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: Khronos PBR Neutral, its offset, compression and desaturation in f32 operation by operation; its truth in f64.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H> { exposure: k.get("exposure") }))),
        )
    }
}
