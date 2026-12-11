//! The reference of vignettes: each pixel's colour scaled by max(0, 1 - s d²), d² = (u² + v²) / 2
//! with u, v the pixel's centre at (2x + 1 - w) / w across the frame (1 at the corners), `s`
//! the knob `strength`. Its output, the contract, is worked in f32 in this order (`strength`
//! read as f32), each quotient, product and sum one correctly rounded operation; beside it, its
//! truth: the same worked in f64 and rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use crate::real::Real;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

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

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let (mut values, mut truth) = (vec![], vec![]);
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let c = colours.values[(y * w + x) as usize];
                values.push(self.pixel::<f32>(c, [x, y, w, h]));
                truth.push(self.pixel::<f64>(c, [x, y, w, h]));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
        io.put::<field::Value<Rgb>>(1, Arc::new(Field { values: truth }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("vignetted").carries("colour"), field::port::<Rgb>("truth").carries("colour").truth_of("vignetted")],
        knobs: crate::edges::field::knobs::CORNERS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }, Write::Output { port: 1, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("vignetted", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "vignetting")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each pixel's colour scaled by max(0, 1 - strength · d²), in f32, each operation correctly rounded; its truth in f64.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength") })),
        )
    }
}
