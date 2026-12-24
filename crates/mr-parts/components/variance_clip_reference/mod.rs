//! The reference of the history clipped by the variance of its neighbourhood (subtype
//! `rejection` `variance_clip`), worked in f64: over the 3x3 pixels around the pixel (a pixel
//! beyond the frame's edge taken as the edge's own, one past the field's end black:
//! [`field::clamped_at`]) per coordinate of the knob `space` ([`field::space`]) the mean `mu`
//! and the standard deviation `sigma`, the root of the mean squared distance from `mu`; the last
//! frame's colour `l`, outside the box `mu +- gamma sigma` on some coordinate, is moved along the
//! line towards `mu` until it lies on the box's face: `l - mu` divided by the largest
//! `|l - mu| / (gamma sigma)` over the coordinates (one with `sigma` 0 and `l` off `mu` puts it
//! on `mu`), and taken back to a colour. The colour held, rounded to f32, is
//! blended with the pixel's by the knob `weight` read as an f32 ([`crate::blend::blend`]). The
//! root and the divisions round, so a technique of this subtype states a rounding bound.
mod known;

use crate::edges::field::space::Space;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    /// The knob `weight` as an f32, read as the techniques read it.
    weight: f32,
    /// The knob `gamma`.
    gamma: f64,
    /// The knob `space`.
    space: Space,
}

/// The pixel `px` of a `size` frame blended with `last` clipped into its neighbours' box.
fn pixel(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, weight: f32, gamma: f64, space: Space) -> Rgb {
    let near: Vec<[f64; 3]> = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| [dx, dy]))
        .map(|d| space.to(&field::clamped_at(colours, px, d, size)))
        .collect();
    let mean = [0, 1, 2].map(|k| near.iter().map(|c| c[k]).sum::<f64>() / 9.0);
    let sigma = [0, 1, 2].map(|k| (near.iter().map(|c| (c[k] - mean[k]).powi(2)).sum::<f64>() / 9.0).sqrt());
    let l = space.to(last);
    let off = [0, 1, 2].map(|k| l[k] - mean[k]);
    let far = (0..3)
        .map(|k| if off[k] == 0.0 { 0.0 } else { off[k].abs() / (gamma * sigma[k]) })
        .fold(0.0_f64, f64::max);
    let held = if far > 1.0 { Rgb(space.from([0, 1, 2].map(|k| mean[k] + off[k] / far)).map(|v| v as f32)) } else { *last };
    let own = field::clamped_at(colours, px, [0, 0], size);
    Rgb([0, 1, 2].map(|k| crate::blend::blend(own[k], held[k], weight)))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| pixel(c, px, size, last, self.weight, self.gamma, self.space));
    }
}

pub type Is<'s> = crate::nodes::colour_history::ColourHistory<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: [
            &crate::edges::field::knobs::HISTORY[..],
            &[KnobDecl { name: "gamma", default: 1.0, doc: "the box's half width in standard deviations of the 3x3 colours", ..Default::default() }],
            &[field::space::KNOB],
        ]
        .concat(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference"), ("rejection", "variance_clip")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: last frame's colour clipped towards the 3x3 mean into mean +- gamma sigma in the space chosen, in f64, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { weight: k.get("weight") as f32, gamma: k.get("gamma"), space: Space::of(k.get("space")) })),
        )
    }
}
