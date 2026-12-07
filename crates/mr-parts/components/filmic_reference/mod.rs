//! The reference of Hable's filmic curve over a field of colour: each channel `c` (negative
//! ones taken as 0) times `exposure` through f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) +
//! 0.018) (the published (x (A x + C B) + D E) / (x (A x + B) + D F) - E / F as one fraction)
//! over f(`white`), the knobs as the technique reads them (f32), worked in f64 and rounded to
//! f32 once.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node {
    exposure: f64,
    white: f64,
}

fn curve(x: f64) -> f64 {
    x * (0.042 * x + 0.005) / (x * (0.045 * x + 0.15) + 0.018)
}

impl Node {
    fn channel(&self, c: f32) -> f32 {
        let c = (c as f64).max(0.0);
        (curve(c * self.exposure) / curve(self.white)) as f32
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| c.map(|c| self.channel(c)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: field::exposure::FILMIC.to_vec(),
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("toned", camera_data::pixels) }],
        meta: &[("is", "reference"), ("effect", "filmic")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: Hable's filmic curve per channel c >= 0 times exposure, over f(white), in f64.",
            mr_core::node_maker(|k| {
                let at = |name| k.get(name) as f32 as f64;
                Box::new(Node { exposure: at("exposure"), white: at("white") })
            }),
        )
    }
}
