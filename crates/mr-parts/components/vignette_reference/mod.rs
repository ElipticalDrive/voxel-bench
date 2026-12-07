//! The reference of vignettes: each pixel's colour scaled by max(0, 1 - s d²), d² = (u² + v²) / 2
//! with u, v the pixel's centre at (2x + 1 - w) / w across the frame (1 at the corners), `s`
//! the knob `strength`, worked in f32 in this order, each quotient, product and sum one
//! correctly rounded operation.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    strength: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let (fw, fh) = (w as f32, h as f32);
                let u = (x as f32 * 2.0 + 1.0 - fw) / fw;
                let v = (y as f32 * 2.0 + 1.0 - fh) / fh;
                let k = (1.0 - self.strength * ((u * u + v * v) * 0.5)).max(0.0);
                values.push(colours.values[(y * w + x) as usize].map(|c| c * k));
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
            "Reference: each pixel's colour scaled by max(0, 1 - strength · d²), in f32, each operation correctly rounded.",
            mr_core::node_maker(|k| Box::new(Node { strength: k.get("strength") as f32 })),
        )
    }
}
