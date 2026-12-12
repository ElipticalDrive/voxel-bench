//! The reference of tone curves over a field of colour: each channel `c` (negative ones taken
//! as 0) mapped to `c (1 + c / w²) / (1 + c)` with `w` the knob `white` and `w²` its square.
//! Its output, the contract, is worked in f32 in the order written (`white` read as f32), each
//! sum, product and quotient one correctly rounded operation; beside it, its truth: the same
//! worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node<const H: u32> {
    white: f64,
}

impl<const H: u32> Node<H> {
    fn channel<R: Real>(&self, c: f32) -> f32 {
        let (c, w) = (R::of(c as f64), R::of(self.white));
        let c = if c > R::of(0.0) { c } else { R::of(0.0) };
        let curved = c * (R::of(1.0) + c / (w * w));
        (curved / (R::of(1.0) + c)).f32()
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
        knobs: crate::edges::field::knobs::WHITE.to_vec(),
        functions: vec![field::map::with_truth(FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) })],
        meta: &[("is", "reference"), ("effect", "curve")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each channel c >= 0 to c (1 + c / white²) / (1 + c), in f32 operation by operation; its truth in f64.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H> { white: k.get("white") }))),
        )
    }
}
