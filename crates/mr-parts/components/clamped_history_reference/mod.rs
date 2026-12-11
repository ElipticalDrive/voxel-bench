//! The reference of the history clamped into its neighbourhood (subtype `rejection` `clamp`):
//! per channel the nine colours of the 3x3 pixels around the pixel (a pixel beyond the frame's
//! edge taken as the edge's own, one past the field's end black: [`field::clamped_at`]) are
//! sorted, the last frame's colour is held between the first and the last of them, and the
//! pixel's colour is blended with it by the knob `weight` read as an f32
//! ([`crate::blend::blend`]: `last + w (c - last)`, exact and rounded once). Sorting, holding
//! and the blend round nothing but the blend's one rounding, so a technique of this subtype is
//! held to equality.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// The knob `weight` as an f32, read as the techniques read it.
    weight: f32,
}

/// The pixel `px` of a `size` frame blended with `last` held within its neighbours' range.
fn pixel(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, weight: f32) -> Rgb {
    let near: Vec<Rgb> = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| [dx, dy]))
        .map(|d| field::clamped_at(colours, px, d, size))
        .collect();
    let own = near[4];
    Rgb([0, 1, 2].map(|k| {
        let mut values: Vec<f32> = near.iter().map(|c| c[k]).collect();
        values.sort_by(f32::total_cmp);
        let held = if last[k] < values[0] { values[0] } else if last[k] > values[8] { values[8] } else { last[k] };
        crate::blend::blend(own[k], held, weight)
    }))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| pixel(c, px, size, last, self.weight));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: crate::edges::field::knobs::HISTORY.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("rejection", "clamp")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: last frame's colour held within the sorted 3x3 colours' range per channel, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { weight: k.get("weight") as f32 })),
        )
    }
}
