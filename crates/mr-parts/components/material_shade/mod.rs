//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss. With textures (pictures fed): in place of the
//! flat colour the texel at the place on the side hit, where the material has a picture there.
mod known;

use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Set},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Has, Io, Nil, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The features it supports, every one held.
type Features = Has<sky::Lit, Has<Textured, Nil>>;

/// The colour of a hit, made with the features `F`: lit, the sky on a miss and the colour times
/// the light on the face's side; unlit, black and the colour as it is.
fn colour<S: Set, F: Set>(h: &Hit<S>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let at = || (ray_query::side(h.part::<Orientation>()), h.part::<Place>());
    let surface = || pictures::surface(list, pics, h.material, at);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    Rgb(sky::lit::colour(h.material, lit, |sky| sky, surface, n, |c, _| c))
}

/// The node, made with the features `F`; its field: the parts its hits hold.
struct Node<F>(u32, PhantomData<F>);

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
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| colour(h, list, &f, pics)).collect();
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
            crate::edges::the_world::port("lights").reads("lighting.sky").only_with(sky::LIGHTING),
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
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
