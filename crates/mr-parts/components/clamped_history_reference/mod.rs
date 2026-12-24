//! The reference of the history clamped into its neighbourhood (subtype `rejection` `clamp`),
//! in the space of the knob `space` ([`field::space`]), worked in f64: per coordinate the nine
//! colours of the 3x3 pixels around the pixel (a pixel beyond the frame's edge taken as the
//! edge's own, one past the field's end black: [`field::clamped_at`]) are sorted; the last
//! frame's colour, its coordinates all between the first and the last of them, is kept as given,
//! else held there per coordinate and taken back to a colour, rounded to f32. The pixel's colour
//! is blended with it by the knob `weight` read as an f32 ([`crate::blend::blend`]:
//! `last + w (c - last)`, exact and rounded once). In RGB the coordinates are the channels, and
//! sorting, holding and the blend round nothing but the blend's one rounding; in YCoCg the
//! coordinates are exact in f64 and the colour back is rounded once. A technique of this
//! subtype is held to equality.
mod known;

use crate::edges::field::space::Space;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// The knob `weight` as an f32, read as the techniques read it.
    weight: f32,
    /// The knob `space`.
    space: Space,
}

/// The pixel `px` of a `size` frame blended with `last` held within its neighbours' range in
/// `space`.
fn pixel(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, weight: f32, space: Space) -> Rgb {
    let near: Vec<Rgb> = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| [dx, dy]))
        .map(|d| field::clamped_at(colours, px, d, size))
        .collect();
    let coords: Vec<[f64; 3]> = near.iter().map(|c| space.to(c)).collect();
    let l = space.to(last);
    let held = [0, 1, 2].map(|k| {
        let mut values: Vec<f64> = coords.iter().map(|c| c[k]).collect();
        values.sort_by(f64::total_cmp);
        if l[k] < values[0] { Some(values[0]) } else if l[k] > values[8] { Some(values[8]) } else { None }
    });
    let h = if held.iter().all(Option::is_none) {
        *last
    } else {
        Rgb(space.from([0, 1, 2].map(|k| held[k].unwrap_or(l[k]))).map(|v| v as f32))
    };
    let own = near[4];
    Rgb([0, 1, 2].map(|k| crate::blend::blend(own[k], h[k], weight)))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| pixel(c, px, size, last, self.weight, self.space));
    }
}

pub type Is<'s> = crate::nodes::colour_history::ColourHistory<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: [&crate::edges::field::knobs::HISTORY[..], &[field::space::KNOB]].concat(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference"), ("rejection", "clamp")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: last frame's colour held within the sorted 3x3 colours' range per coordinate of the space chosen, in f64, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { weight: k.get("weight") as f32, space: Space::of(k.get("space")) })),
        )
    }
}
