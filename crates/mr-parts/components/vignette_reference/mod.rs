//! The reference of vignettes: each pixel's colour scaled by max(0, 1 - s d²), d² = (u² + v²) / 2
//! with u, v the pixel's centre at (2x + 1 - w) / w across the frame (1 at the corners), `s`
//! the knob `strength`. Its output, the contract, is worked in f32 in this order (`strength`
//! read as f32), each quotient, product and sum one correctly rounded operation; beside it, its
//! truth: the same worked in f64 and rounded to f32 once.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Component, FnDecl};

struct Node {
    strength: f64,
}

impl Node {
    /// The colour `c` of pixel `x`, `y` in a frame `w` x `h`, vignetted.
    fn pixel<R: Real>(&self, c: Rgb, [x, y, w, h]: [u32; 4]) -> Rgb {
        let (fw, fh) = (R::of(w as f64), R::of(h as f64));
        let (one, two) = (R::of(1.0), R::of(2.0));
        let u = (R::of(x as f64) * two + one - fw) / fw;
        let v = (R::of(y as f64) * two + one - fh) / fh;
        let k = (one - R::of(self.strength) * ((u * u + v * v) * R::of(0.5))).max(R::of(0.0));
        Rgb(c.map(|c| (R::of(c as f64) * k).f32()))
    }
}

crate::called::called!(
    Node, field::map::run_with_truth,
    |node, [x, y], [w, h], c: &Rgb| node.pixel::<f32>(*c, [x, y, w, h]),
    |node, [x, y], [w, h], c: &Rgb| node.pixel::<f64>(*c, [x, y, w, h])
);

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour"), field::port::<Rgb>("truth").carries("colour").truth_of("colour")],
        knobs: crate::edges::field::knobs::CORNERS.to_vec(),
        functions: field::map::with_truth(FnDecl { apis: vec!["scalar"], ..field::map::function("vignetted", &camera_data::PIXELS) }),
        meta: &[("is", "reference"), ("effect", "vignetting")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each pixel's colour scaled by max(0, 1 - strength · d²), in f32, each operation correctly rounded; its truth in f64.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength") })),
        )
    }
}
