//! The reference of the colour fringes on one finished image, written another way than the
//! technique: the frame is split into its three channel planes (one past the colours' end
//! black), the red plane's rows moved `n` pixels right and the blue plane's `n` left, each row
//! filled out with its own edge value, and the planes put together again; the node's rows are
//! then taken.
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

struct Node {
    n: usize,
}

/// Plane `k` of `colours`, a frame `w` x `h`, each row moved by `by` pixels (right where
/// positive), its edge value repeated into the gap.
fn plane(colours: &[Rgb], [w, h]: [usize; 2], k: usize, by: isize) -> Vec<f32> {
    let flat: Vec<f32> = (0..w * h).map(|i| colours.get(i).map_or(0.0, |c| c[k])).collect();
    let mut out = Vec::with_capacity(w * h);
    // A frame without columns has no rows to move (and chunks of none are refused).
    for row in flat.chunks(w.max(1)) {
        let n = by.unsigned_abs().min(w);
        if by >= 0 {
            out.extend(std::iter::repeat_n(row[0], n));
            out.extend_from_slice(&row[..w - n]);
        } else {
            out.extend_from_slice(&row[n..]);
            out.extend(std::iter::repeat_n(row[w - 1], n));
        }
    }
    out
}

/// The knob `n` read as the WGSL reads it (an f32), truncated, within 0 ..= 16.
fn offset(n: f64) -> usize {
    (n as f32).clamp(0.0, 16.0) as usize
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let size = [w as usize, h as usize];
        let n = self.n as isize;
        let moved = |(k, by)| plane(&colours.values, size, k, by);
        let [r, g, b] = [(0, n), (1, 0), (2, -n)].map(moved);
        let out = field::Field::from_fn(io.extent, io.rows, |[x, y]| {
            let i = (y * w + x) as usize;
            [r[i], g[i], b[i]]
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("shifted").carries("colour")],
        knobs: vec![KnobDecl {
            name: "n",
            default: 2.0,
            doc: "how many pixels red is read to the left and blue to the right, 0 to 16 (its whole part, clamped); 0 the input given back as it is",
            ..Default::default()
        }],
        functions: vec![field::window::function("shifted", camera_data::pixels, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "fringing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: colour fringes, the red plane's rows moved n pixels right and the blue plane's n left, the planes put together again.",
            mr_core::node_maker(|k| Box::new(Node { n: offset(k.get("n")) })),
        )
    }
}
