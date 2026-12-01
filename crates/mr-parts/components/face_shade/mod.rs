//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::Hit,
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

/// The function per pixel.
#[inline]
fn shade(h: &Hit, list: &[materials::Material], l: &Lights) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let base = match list.len() {
        0 => return [0.0; 3],
        n => list[(h.material as usize - 1).min(n - 1)].colour,
    };
    let light = match h.normal {
        [0, 0, 0] | [0, 1, 0] => l.sides[2],
        [0, -1, 0] => l.sides[3],
        [x, 0, 0] => l.sides[usize::from(x < 0)],
        [_, _, z] => l.sides[4 + usize::from(z < 0)],
    };
    base.map(|c| c * light)
}

/// The same per pixel, in WGSL.
const WGSL: &str = "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: Hit) -> Rgb {
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
    let n = vec3<i32>(h.nx, h.ny, h.nz);
    var light = l.zp;
    if (all(n == vec3<i32>(0, 0, 0)) || all(n == vec3<i32>(0, 1, 0))) {
        light = l.yp;
    } else if (all(n == vec3<i32>(0, -1, 0))) {
        light = l.yn;
    } else if (n.y == 0 && n.z == 0) {
        light = select(l.xp, l.xn, n.x < 0);
    } else if (n.z < 0) {
        light = l.zn;
    }
    return Rgb(m.r * light, m.g * light, m.b * light);
}
";

pub struct Node;

/// `colour` per pixel, for scalar code built together.
#[inline]
pub fn colour(_: &Node, _: [u32; 2], _: [u32; 2], h: &Hit, list: &materials::Value, l: &Lights) -> Rgb {
    shade(h, list, l)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: &field::Value<Hit> = io.input(0);
        let (list, l): (&materials::Value, &Lights) = (io.input(2), io.input(3));
        let out = Field { values: hits.rows(io.extent[0], io.rows).iter().map(|h| shade(h, list, l)).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Colour from the material, times the light on the face's side; sky on a miss.",
        inputs: vec![field::port::<Hit>("hits"), camera_data::port("view"), materials::port("materials"), lights::port("lights")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
            ],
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
