//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit. Without lighting: the material's colour as it is, black on a miss
//! (the lights are then neither bound nor read).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Orient, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

/// The material's colour as the list states it (black for none).
#[inline]
fn base<O: Orient>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    match list.len() {
        0 => [0.0; 3],
        n => list[(h.material as usize - 1).min(n - 1)].colour,
    }
}

/// The function per pixel, lit.
#[inline]
fn shade(h: &Hit<Orientation>, list: &[materials::Material], l: &Lights) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    base(h, list).map(|c| c * l.side(h.orientation.0))
}

/// The function per pixel, unlit.
#[inline]
fn flat<O: Orient>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    if h.material == 0 { [0.0; 3] } else { base(h, list) }
}

/// The same per pixel, in WGSL.
const WGSL: &str = "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
$with lighting
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
$else
    if (h.material == 0u) { return Rgb(0.0, 0.0, 0.0); }
$end
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
$with lighting
    // The side the orientation looks most towards (Lights::side).
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    let neg = n[axis] < 0.0;
    var light = select(l.xp, l.xn, neg);
    if (axis == 1) { light = select(l.yp, l.yn, neg); }
    if (axis == 2) { light = select(l.zp, l.zn, neg); }
    if (all(n == vec3<f32>(0.0))) { light = l.yp; }
    return Rgb(m.r * light, m.g * light, m.b * light);
$else
    return Rgb(m.r, m.g, m.b);
$end
}
";

/// The node; `LIT`: made with lighting.
pub struct Node<const LIT: bool>;

/// `colour` per pixel unlit, for scalar code built together (hits holding no part).
#[inline]
pub fn colour(_: &Node<false>, _: [u32; 2], _: [u32; 2], h: &Hit, list: &materials::Value) -> Rgb {
    flat(h, list)
}

/// Unlit, its hits holding the orientation (another reader reads it).
pub mod wide {
    use super::*;

    #[inline]
    pub fn colour(_: &Node<false>, _: [u32; 2], _: [u32; 2], h: &Hit<Orientation>, list: &materials::Value) -> Rgb {
        flat(h, list)
    }
}

/// Made with lighting.
pub mod lit {
    use super::*;

    /// `colour` per pixel lit, for scalar code built together.
    #[inline]
    pub fn colour(_: &Node<true>, _: [u32; 2], _: [u32; 2], h: &Hit<Orientation>, list: &materials::Value, l: &Lights) -> Rgb {
        shade(h, list, l)
    }
}

/// Unlit, over hits holding `O`.
fn unlit<O: Orient>(io: &mut Io, hits: &field::Value<Hit<O>>) {
    let list: &materials::Value = io.input(2);
    let values = hits.rows(io.extent[0], io.rows).iter().map(|h| flat(h, list)).collect();
    io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
}

impl<const LIT: bool> DynNode for Node<LIT> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let any = io.value(0).expect("hits bound");
        if let Some(hits) = any.downcast_ref::<field::Value<Hit>>() {
            return unlit(io, &hits.clone());
        }
        let hits: field::Value<Hit<Orientation>> = io.input::<field::Value<Hit<Orientation>>>(0).clone();
        if !LIT {
            return unlit(io, &hits);
        }
        let list: &materials::Value = io.input(2);
        let l: &Lights = io.input(3);
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| shade(h, list, l)).collect();
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Colour from the material, times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads_with(ray_query::ORIENTATION, lights::LIGHTING),
            camera_data::port("view"),
            materials::port("materials"),
            lights::port("lights").only_with(lights::LIGHTING),
        ],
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
        new: mr_core::node_maker(|k| if k.with(lights::LIGHTING.name) { Box::new(Node::<true>) } else { Box::new(Node::<false>) }),
        code: vec![
            ("wgsl", WGSL),
            (
                "scalar",
                concat!("$with lighting\n", module_path!(), "::lit::{colour}\n$else\n$holds hits.orientation\n", module_path!(), "::wide::{colour}\n$else\n", module_path!(), "::{colour}\n$end\n$end"),
            ),
        ],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
