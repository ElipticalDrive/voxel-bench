//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit. Without lighting: the material's colour as it is, black on a miss
//! (the lights are then neither bound nor read).
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Set, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The material's colour as the list states it (black for none).
#[inline]
fn base<O: Set>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    match list.len() {
        0 => [0.0; 3],
        n => list[(h.material as usize - 1).min(n - 1)].colour,
    }
}

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side; unlit, black and the colour as it is.
#[inline]
fn shade<O: Set, F: Set>(h: &Hit<O>, list: &[materials::Material], f: &F) -> Rgb {
    let lit = f.get::<lights::Lit>();
    if h.material == 0 {
        return lit.map_or([0.0; 3], |l| l.sky);
    }
    let c = base(h, list);
    match lit {
        Some(l) => c.map(|c| c * l.side(h.part::<Orientation>())),
        None => c,
    }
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

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
pub fn colour<O: Set, F: Set>(_: &Node<F>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F) -> Rgb {
    shade(h, list, &f)
}
ray_query::holdings!(colour<>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: lights::Lit => l: &Lights]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let f = F::NONE.with::<lights::Lit>(|| *io.input::<Lights>(3));
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| shade(h, list, &f)).collect();
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, PhantomData))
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
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting])),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "Colour from the material, times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    }
}
