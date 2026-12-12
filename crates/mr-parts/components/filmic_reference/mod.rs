//! The reference of Hable's filmic curve over a field of colour: each channel `c` (negative
//! ones taken as 0) times `exposure` through f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) +
//! 0.018) (the published (x (A x + C B) + D E) / (x (A x + B) + D F) - E / F as one fraction)
//! over f(`white`). Its output, the contract, is worked in f32 in the order written (the knobs
//! read as f32), each product, sum and quotient one correctly rounded operation; beside it,
//! its truth: the same worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node<const H: u32> {
    exposure: f64,
    white: f64,
}

/// Hable's curve as one fraction.
fn curve<R: Real>(x: R) -> R {
    (x * (R::of(0.042) * x + R::of(0.005))) / (x * (R::of(0.045) * x + R::of(0.15)) + R::of(0.018))
}

impl<const H: u32> Node<H> {
    fn channel<R: Real>(&self, c: f32) -> f32 {
        let c = R::of(c as f64);
        let c = if c > R::of(0.0) { c } else { R::of(0.0) };
        (curve(c * R::of(self.exposure)) / curve(R::of(self.white))).f32()
    }
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run_with_truth(io, |_, c: &Rgb| (Rgb::at::<H>(c.map(|c| self.channel::<f32>(c))), Rgb::at::<H>(c.map(|c| self.channel::<f64>(c)))));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour"), field::port::<Rgb>("truth").carries("colour").truth_of("toned")],
        knobs: field::exposure::FILMIC.to_vec(),
        functions: vec![field::map::with_truth(FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) })],
        meta: &[("is", "reference"), ("effect", "filmic")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: Hable's filmic curve per channel c >= 0 times exposure, over f(white), in f32 operation by operation; its truth in f64.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H> { exposure: k.get("exposure"), white: k.get("white") }))),
        )
    }
}
