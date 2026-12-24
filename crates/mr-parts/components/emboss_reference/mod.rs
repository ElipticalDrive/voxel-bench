//! The reference of the emboss on one finished image. Per channel the exact value 1/2 + s (a - b),
//! s = `strength` (in steps of 1/256, held to 0 ..= 4), a the neighbour
//! `direction` (eighth turns clockwise from the upper left, held to 0 ..= 7) points to and b
//! the one behind, a pixel beyond the frame's edge the edge's own and one past the colours' end
//! black. Its terms 1/2, s a and -s b are each exact in f64 (s has at most 11 significant bits),
//! so their sum is held as an f64 expansion and rounded once to the nearest f32, ties to even
//! ([`crate::mean::rounded_sum`]), another way than the technique's integer digits.
mod known;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

struct Node {
    s: f64,
    direction: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let ahead = field::window::DIRECTIONS[self.direction as usize].map(i64::from);
        let s = self.s;
        field::window::run(io, |[x, y], colours, [w, h]| {
            let at = |sign: i64| {
                let (x, y) = (i64::from(x) + sign * ahead[0], i64::from(y) + sign * ahead[1]);
                let i = (y.clamp(0, i64::from(h) - 1) * i64::from(w) + x.clamp(0, i64::from(w) - 1)) as usize;
                field::any(colours, i)
            };
            let (a, b) = (at(1), at(-1));
            Rgb([0, 1, 2].map(|k| {
                crate::mean::rounded_sum(&[0.5, s * f64::from(a[k]), -(s * f64::from(b[k]))])
            }))
        });
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::EMBOSS.to_vec(),
        functions: vec![field::window::function("embossed", &camera_data::PIXELS, vec!["scalar"])],
        meta: &[("is", "reference"), ("effect", "embossing")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the emboss on one image, 1/2 plus the difference of two opposite neighbours times strength/256 as an exact sum rounded once.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    s: k.get("strength").clamp(0.0, 4.0),
                    direction: (k.get("direction") as u32).clamp(0, 7),
                })
            }),
        )
    }
}
