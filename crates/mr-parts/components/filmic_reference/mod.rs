//! The reference of Hable's filmic curve over a field of colour: each channel `c` (negative
//! ones taken as 0) times `exposure` through f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) +
//! 0.018) (the published (x (A x + C B) + D E) / (x (A x + B) + D F) - E / F as one fraction)
//! over f(`white`), the knobs as the technique reads them (f32), worked in f32 in the order
//! written, each product, sum and quotient one correctly rounded operation: the arithmetic the
//! technique promises (`field::exposure::filmic`), written the plain way.
mod known;

use crate::edges::field::exposure;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node {
    exposure: f32,
    /// f(white).
    top: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (e, top) = (self.exposure, self.top);
        field::map::run(io, |_, c: &Rgb| Rgb(c.map(|c| exposure::filmic_channel(c, e, top))));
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
            "Reference: Hable's filmic curve per channel c >= 0 times exposure, over f(white), in f32 operation by operation.",
            mr_core::node_maker(|k| {
                let top = exposure::filmic(k.get("white") as f32);
                Box::new(Node { exposure: k.get("exposure") as f32, top })
            }),
        )
    }
}
