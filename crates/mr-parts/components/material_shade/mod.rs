//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss. With textures (pictures fed): in place of the
//! flat colour the texel at the place on the side hit, where the material has a picture there.
//! With mip levels too (levels fed): the texel of the level the ray's footprint at the hit
//! chooses, as every shader reads pictures (`materials::Seen::surface`).
mod known;


use crate::edges::{
    field,
    the_world::lighting::sky,
    the_world::materials::{self, levels::Mipped, pictures::Textured},
    ray_query::{Hit, Orientation},
};
use mr_core::{Members, Component, DynNode, Has, Io, Nil};
use crate::image::Rgb;
use crate::nodes::shading;

/// The features it supports, every one held.
type Features = Has<sky::Lit, Has<Textured, Has<Mipped, Nil>>>;

/// The colour of a hit, made with the features `F`: lit, the sky on a miss and the colour times
/// the light on the face's side; unlit, black and the colour as it is. With levels, the texel of
/// the level the ray's footprint chooses.
fn colour<S: Members, F: Members>(h: &Hit<S>, list: &[materials::Material], f: &F, seen: materials::Seen) -> Rgb {
    let surface = || seen.surface(h, list);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    sky::lit::colour(h.material, lit, |sky| sky, surface, n, |c, _| c)
}

/// The node, made with the features `F`.
struct Node(mr_core::Chosen<Features>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        shading::run(io, self.0, |_, h, list, f, seen| colour::<_, _>(h, list, f, seen))
    }
}

pub type Is<'s> = crate::nodes::shading::Shading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: shading::ports(crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![shading::function(vec!["scalar"])],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| Box::new(Node(mr_core::made_with::<Features>(k)))),
        )
    })
}
