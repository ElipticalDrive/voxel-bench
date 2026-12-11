//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss. With textures (pictures fed): in place of the
//! flat colour the texel at the place on the side hit, where the material has a picture there.
mod known;

use std::marker::PhantomData;

use crate::edges::{
    field,
    the_world::lighting::sky,
    the_world::materials::{self, pictures::{Textures, Textured}},
    ray_query::{self, Hit, Orientation, Set},
};
use mr_core::{Component, DynNode, Has, Io, Nil, PickParts};
use crate::image::Rgb;
use crate::nodes::shading;

/// The features it supports, every one held.
type Features = Has<sky::Lit, Has<Textured, Nil>>;

/// The colour of a hit, made with the features `F`: lit, the sky on a miss and the colour times
/// the light on the face's side; unlit, black and the colour as it is.
fn colour<S: Set, F: Set>(form: crate::image::Form, h: &Hit<S>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let surface = || shading::surface(h, list, pics);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    Rgb(sky::lit::colour(form, h.material, lit, |sky| sky, surface, n, |c, _| c))
}

/// The node, made with the features `F`; its field: the parts its hits hold.
struct Node<F>(u32, crate::image::Form, PhantomData<F>);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let form = self.1;
        shading::run::<S, F>(io, |_, h, list, f, pics| colour(form, h, list, f, pics))
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32, crate::image::Form);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: shading::ports(crate::edges::the_world::port("lights").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![shading::function(vec!["scalar"])],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<Features, _>(k, Make(ray_query::held_in(k, 0), crate::image::Form::of(k)))),
        )
    })
}
