//! The reference of quantising a view's colours to 8 bits: ordered dithering by the 4x4 Bayer
//! matrix, written out as a table, one pixel at a time: each channel taken into [0, 1], in f64,
//! to floor(255 c + (M + 1/2) / 16), M the table's entry at the pixel's column and row modulo 4.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    colour8::Rgb8,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let w = io.extent[0];
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let m = BAYER[y as usize % 4][x as usize % 4] as f64;
                let c = colours.values[(y * w + x) as usize];
                let level = |c: f32| ((c as f64).clamp(0.0, 1.0) * 255.0 + (m + 0.5) / 16.0).floor().min(255.0) as u8;
                values.push(Rgb8::of(c.map(level)));
            }
        }
        io.put::<field::Value<Rgb8>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb8>("dithered")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("dithered", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: ordered dithering to 8 bits by the 4x4 Bayer table, in f64.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
