//! The reference of grading one finished image by the stated matrix
//! ([`field::matrix::stated`], whole numbers of 1/2048), written another way than the
//! technique: each output channel is sum over j of q_j c_j / 2048 with the signed entries as
//! they are, the sum held as an exact f64 expansion and rounded once to the nearest f32
//! ([`field::mean::rounded`], the weight 2048 made up with a 0).
mod known;

use std::sync::Arc;

use crate::edges::{camera_data, field};
use crate::image::Rgb;
use field::matrix::ONE;
use mr_core::{Component, DynNode, FnDecl, Io};

struct Node {
    matrix: [[i32; 3]; 3],
}

/// Row `q` applied to `c`, rounded once.
fn mix(q: &[i32; 3], c: &Rgb) -> f32 {
    field::mean::rounded(&[(c[0], q[0]), (c[1], q[1]), (c[2], q[2]), (0.0, ONE - q.iter().sum::<i32>())])
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let w = io.extent[0];
        let out = field::Field::from_fn(io, |[x, y]| {
            let c = colours.values[(y * w + x) as usize];
            Rgb(self.matrix.map(|q| mix(&q, &c)))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: field::matrix::KNOBS.to_vec(),
        functions: vec![FnDecl { apis: vec!["scalar"], ..field::map::function("graded", &camera_data::PIXELS) }],
        meta: &[("is", "reference"), ("effect", "grading")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: grading by the stated matrix, each channel its row's signed mix summed exactly and rounded once.",
            mr_core::node_maker(|k| Box::new(Node { matrix: field::matrix::of(k) })),
        )
    }
}
