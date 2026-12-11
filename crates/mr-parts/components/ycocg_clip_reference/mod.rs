//! The reference of the history clamped in YCoCg (subtype `rejection` `ycocg_clip`), worked in
//! f64: the YCoCg of a colour is `(r/4 + g/2 + b/4, r/2 - b/2, -r/4 + g/2 - b/4)`, its colour
//! back `(y + co - cg, y + cg, y - co - cg)`. Over the 3x3 pixels around the pixel (a pixel
//! beyond the frame's edge taken as the edge's own, one past the field's end black:
//! [`field::clamped_at`]) the least and the greatest of each of the three; the last frame's
//! colour, its YCoCg outside that box on any of them, is held within it there and taken back to
//! a colour, rounded to f32, else kept as given. The colour held is blended with the pixel's by
//! the knob `weight` read as an f32 ([`crate::blend::blend`]). The f32 sums of a technique round
//! where these do not, so a technique of this subtype states a rounding bound.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// The knob `weight` as an f32, read as the techniques read it.
    weight: f32,
}

/// The YCoCg of a colour.
fn ycocg(c: &Rgb) -> [f64; 3] {
    let [r, g, b] = c.map(f64::from);
    [r / 4.0 + g / 2.0 + b / 4.0, r / 2.0 - b / 2.0, -r / 4.0 + g / 2.0 - b / 4.0]
}

/// The pixel `px` of a `size` frame blended with `last` held within its neighbours' YCoCg box.
fn pixel(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, weight: f32) -> Rgb {
    let near: Vec<Rgb> = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| [dx, dy]))
        .map(|d| field::clamped_at(colours, px, d, size))
        .collect();
    let boxed: Vec<[f64; 3]> = near.iter().map(ycocg).collect();
    let lo = [0, 1, 2].map(|k| boxed.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min));
    let hi = [0, 1, 2].map(|k| boxed.iter().map(|c| c[k]).fold(f64::NEG_INFINITY, f64::max));
    let l = ycocg(last);
    let held = if (0..3).all(|k| lo[k] <= l[k] && l[k] <= hi[k]) {
        *last
    } else {
        let [y, co, cg] = [0, 1, 2].map(|k| l[k].clamp(lo[k], hi[k]));
        Rgb([y + co - cg, y + cg, y - co - cg].map(|v| v as f32))
    };
    let own = near[4];
    Rgb([0, 1, 2].map(|k| crate::blend::blend(own[k], held[k], weight)))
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
        meta: &[("is", "reference"), ("rejection", "ycocg_clip")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: last frame's colour held within the 3x3 colours' YCoCg range, in f64, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { weight: k.get("weight") as f32 })),
        )
    }
}
