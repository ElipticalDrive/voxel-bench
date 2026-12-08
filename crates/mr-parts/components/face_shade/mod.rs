//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit. Without the feature `lighting` (not requested by its view): the
//! material's colour as it is, black on a miss; the port `lights` then does not exist, so
//! nothing need feed it (with the feature, it must be connected). With the feature `textures`
//! (pictures fed on the port `pictures`): the surface's colour is the texel at the place on the
//! side hit where its material has a picture there, in place of the flat colour, lit alike.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Set},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side; unlit, black and the colour as it is.
#[inline]
fn shade<O: Set, F: Set>(h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let at = || (ray_query::side(h.part::<Orientation>()), h.part::<Place>());
    let surface = || pictures::surface(list, pics, h.material, at);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    Rgb(sky::lit::colour(h.material, lit, |sky| sky, surface, n, |c, _| c))
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!(
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    sky::lit::colour_wgsl!(
        "vec3<f32>(l.r, l.g, l.b)",
        "c"
    )
);

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set>(
    _: &Node<F>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, list, &f, pics.map(|p| &**p))
}
ray_query::holdings!(colour<>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: sky::Lit => l: &Lights, textures: Textured => ref pics: Option<&pictures::Value>]);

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
        let f = F::NONE.with::<sky::Lit>(|| *io.input::<Lights>(3));
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(4));
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| shade(h, list, &f, pics)).collect();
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
    crate::featured::by_view(Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads_with(ray_query::ORIENTATION, sky::LIGHTING)
                .reads_with(ray_query::ORIENTATION, pictures::TEXTURES)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            crate::edges::the_world::port("materials").reads("materials.colours"),
            sky::lit::port("lights").only_with(sky::LIGHTING),
            crate::edges::the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting, textures])),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "Colour from the material, times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
