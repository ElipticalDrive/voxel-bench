//! The reference of the fitted ACES curve over a field of colour: each channel `c` (negative ones
//! taken as 0) mapped to `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)`, taken into [0, 1].
//! Its output, the contract, is worked in f32 in the order written, each product, sum and
//! quotient one correctly rounded operation (the constants f32 too); beside it, its truth: the
//! same worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node<const H: u32>;

fn channel<R: Real>(c: f32) -> f32 {
    let c = R::of(c as f64);
    let c = if c > R::of(0.0) { c } else { R::of(0.0) };
    let numerator = c * (R::of(2.51) * c + R::of(0.03));
    let denominator = c * (R::of(2.43) * c + R::of(0.59)) + R::of(0.14);
    (numerator / denominator).max(R::of(0.0)).min(R::of(1.0)).f32()
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run_with_truth(io, |_, c: &Rgb| (Rgb::at::<H>(c.map(channel::<f32>)), Rgb::at::<H>(c.map(channel::<f64>))));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour"), field::port::<Rgb>("truth").carries("colour").truth_of("toned")],
        functions: vec![field::map::with_truth(FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) })],
        meta: &[("is", "reference"), ("effect", "aces")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the fitted ACES curve per channel c >= 0, at most 1, in f32 operation by operation; its truth in f64.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H>))),
        )
    }
}
