//! The reference of the mosaic on one finished image, written another way than the technique:
//! the frame is cut into its square blocks of side `n` from the top left, and each block, its
//! colour that of its top left pixel (one past the colours' end black), is written out whole
//! (cut at the frame's edges) into a frame of the input's size; the node's rows are then taken.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    n: usize,
}

/// The mosaic of `colours`, a frame `w` x `h`, in blocks of side `n`, the whole frame.
fn blocks(colours: &[Rgb], [w, h]: [usize; 2], n: usize) -> Vec<Rgb> {
    let mut out = vec![Rgb::default(); w * h];
    for top in (0..h).step_by(n) {
        for left in (0..w).step_by(n) {
            let colour = colours.get(top * w + left).copied().unwrap_or_default();
            for row in out[top * w..(top + n).min(h) * w].chunks_mut(w) {
                row[left..(left + n).min(w)].fill(colour);
            }
        }
    }
    out
}

/// The block side the knob `n` asks for: read as the WGSL reads it (an f32), truncated, within
/// 1 ..= 64.
fn block(n: f64) -> usize {
    (n as f32).clamp(1.0, 64.0) as usize
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let whole = blocks(&colours.values, [w as usize, h as usize], self.n);
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| whole[(y * w + x) as usize]);
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("pixelated").carries("colour")],
        knobs: vec![KnobDecl {
            name: "n",
            default: 4.0,
            doc: "the side of the square blocks in pixels, 1 to 64 (its whole part, clamped): each pixel takes its block's top left pixel; 1 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("pixelated", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "mosaic")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the mosaic on one image, each square block of side n written out whole in the colour of its top left pixel.",
            mr_core::node_maker(|k| Box::new(Node { n: block(k.get("n")) })),
        )
    }
}
