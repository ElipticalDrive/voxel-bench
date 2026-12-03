//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit. Without lighting: the material's colour as it is, black on a miss
//! (the lights are then neither bound nor read).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Set, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

/// The material's colour as the list states it (black for none).
#[inline]
fn base<O: Set>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    match list.len() {
        0 => [0.0; 3],
        n => list[(h.material as usize - 1).min(n - 1)].colour,
    }
}

/// The function per pixel, lit.
#[inline]
fn shade<O: Set>(h: &Hit<O>, list: &[materials::Material], l: &Lights) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    base(h, list).map(|c| c * l.side(h.part::<Orientation>()))
}

/// The function per pixel, unlit.
#[inline]
fn flat<O: Set>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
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

/// The node; `LIT`: made with lighting; its field: the parts its hits hold.
pub struct Node<const LIT: bool>(u32);

/// `colour` per pixel unlit, for scalar code built together, its hits holding `O`.
#[inline]
pub fn colour<O: Set>(_: &Node<false>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value) -> Rgb {
    flat(h, list)
}
ray_query::holdings!(colour<>(node: &Node<false>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb);

/// Made with lighting.
pub mod lit {
    use super::*;

    /// `colour` per pixel lit, for scalar code built together, its hits holding `O`.
    #[inline]
    pub fn colour<O: Set>(_: &Node<true>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, l: &Lights) -> Rgb {
        shade(h, list, l)
    }
    ray_query::holdings!(colour<>(node: &Node<true>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>,
        list: &materials::Value, l: &Lights) -> Rgb);
}

/// Unlit, over hits holding `O`.
fn unlit<O: Set>(io: &mut Io, hits: &field::Value<Hit<O>>) {
    let list: &materials::Value = io.input(2);
    let values = hits.rows(io.extent[0], io.rows).iter().map(|h| flat(h, list)).collect();
    io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
}

impl<const LIT: bool> DynNode for Node<LIT> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<const LIT: bool> ray_query::Holding for Node<LIT> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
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
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads_with(ray_query::ORIENTATION, lights::LIGHTING),
            camera_data::port("view"),
            materials::port("materials"),
            lights::port("lights").only_with(lights::LIGHTING),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            (
                "scalar",
                concat!("$with lighting\n", ray_query::holdings_code!(mod "lit", "colour", "hits"), "$else\n", ray_query::holdings_code!("colour", "hits"), "$end\n"),
            ),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "Colour from the material, times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                let held = ray_query::held_in(k, 0);
                if k.with(lights::LIGHTING.name) { Box::new(Node::<true>(held)) } else { Box::new(Node::<false>(held)) }
            }),
        )
    }
}
