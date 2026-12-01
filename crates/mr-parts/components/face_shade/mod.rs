//! Shading by material and face direction only: no lights, no shadows. Sky where nothing was
//! hit.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    ray_query::Hit,
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

const SKY: Rgb = [0.55, 0.7, 0.9];

/// The function per pixel.
#[inline]
fn shade(h: &Hit) -> Rgb {
    if h.material == 0 {
        return SKY;
    }
    let base: Rgb = match h.material {
        1 => [0.45, 0.6, 0.3],
        2 => [0.35, 0.5, 0.25],
        3 => [0.6, 0.55, 0.5],
        4 => [0.8, 0.3, 0.25],
        5 => [0.3, 0.4, 0.75],
        _ => [0.7, 0.7, 0.7],
    };
    let light = match h.normal {
        [0, 0, 0] | [0, 1, 0] => 1.0,
        [0, -1, 0] => 0.45,
        [_, 0, 0] => 0.8,
        _ => 0.65,
    };
    base.map(|c| c * light)
}

/// The same per pixel, in WGSL.
const WGSL: &str = "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: Hit) -> Rgb {
    if (h.material == 0u) { return Rgb(0.55, 0.7, 0.9); }
    var base = vec3<f32>(0.7, 0.7, 0.7);
    switch h.material {
        case 1u: { base = vec3<f32>(0.45, 0.6, 0.3); }
        case 2u: { base = vec3<f32>(0.35, 0.5, 0.25); }
        case 3u: { base = vec3<f32>(0.6, 0.55, 0.5); }
        case 4u: { base = vec3<f32>(0.8, 0.3, 0.25); }
        case 5u: { base = vec3<f32>(0.3, 0.4, 0.75); }
        default: {}
    }
    let n = vec3<i32>(h.nx, h.ny, h.nz);
    var light = 0.65;
    if (all(n == vec3<i32>(0, 0, 0)) || all(n == vec3<i32>(0, 1, 0))) {
        light = 1.0;
    } else if (all(n == vec3<i32>(0, -1, 0))) {
        light = 0.45;
    } else if (n.y == 0 && n.z == 0) {
        light = 0.8;
    }
    let c = base * light;
    return Rgb(c.x, c.y, c.z);
}
";

pub struct Node;

/// `colour` per pixel, for scalar code built together.
#[inline]
pub fn colour(_: &Node, _: [u32; 2], _: [u32; 2], h: &Hit) -> Rgb {
    shade(h)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: &field::Value<Hit> = io.input(0);
        let out = Field { values: hits.rows(io.extent[0], io.rows).iter().map(shade).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Colour from the material, darkened by the face's direction; sky on a miss.",
        inputs: vec![field::port::<Hit>("hits"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |_| Box::new(Node),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{colour}"))],
        role: mr_core::Role::Technique,
        known: mr_core::known::none,
    }
}
