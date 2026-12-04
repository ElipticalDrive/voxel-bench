//! The reference of vignettes: each pixel's colour scaled by max(0, 1 - s d²), d² = (u² + v²) / 2
//! with u, v the pixel's centre at (x + 1/2) / w · 2 - 1 across the frame (1 at the corners), `s`
//! the knob `strength`, worked in f64 and rounded to f32 once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    strength: f64,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let u = (x as f64 + 0.5) / w as f64 * 2.0 - 1.0;
                let v = (y as f64 + 0.5) / h as f64 * 2.0 - 1.0;
                let k = (1.0 - self.strength * (u * u + v * v) / 2.0).max(0.0);
                values.push(colours.values[(y * w + x) as usize].map(|c| (c as f64 * k) as f32));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("vignetted").carries("colour")],
        knobs: vec![KnobDecl { name: "strength", default: 0.5, doc: "how dark the corners become (1: black)", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("vignetted", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "vignetting")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each pixel's colour scaled by max(0, 1 - strength · d²), in f64.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength") })),
        )
    }
}
