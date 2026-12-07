//! The reference of the Khronos PBR Neutral tone mapper over a field of colour: each channel
//! (negative ones taken as 0) times `exposure` (as the technique reads it, an f32), the
//! smallest channel's offset (x - 6.25 x² below 0.08, else 0.04) taken off, a peak from 0.76 on
//! compressed to 1 - 0.0576 / (peak + 0.24 - 0.76), the colour scaled to it and mixed towards
//! it by 1 - 1 / (0.15 (peak - new peak) + 1); worked in f32 in the order written, each
//! product, sum and quotient one correctly rounded operation: the arithmetic the technique
//! promises (`field::exposure::neutral`), written the plain way.
mod known;

use crate::edges::field::exposure;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node {
    exposure: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| exposure::neutral(*c, self.exposure));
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
            "Reference: Khronos PBR Neutral, its offset, compression and desaturation in f32 operation by operation.",
            mr_core::node_maker(|k| Box::new(Node { exposure: k.get("exposure") as f32 })),
        )
    }
}
