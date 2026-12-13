//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss. With textures (pictures fed): in place of the
//! flat colour the texel at the place on the side hit, where the material has a picture there.
//! With mip levels too (levels fed): the texel of the level the pixel's footprint at the hit
//! chooses, the footprint in `f64` by its definition (`levels::footprint64`); level 0 the
//! nearest texel as without.
mod known;

use std::marker::PhantomData;

use crate::edges::{
    field,
    the_world::lighting::sky,
    camera_data::View,
    the_world::materials::{self, levels::{self, Levels, Mipped}, pictures::{Textures, Textured}},
    ray_query::{self, Direction, Hit, Orientation, Place, Set},
};
use mr_core::{Access, Component, DynNode, Has, Io, Nil, Read};
use crate::image::Rgb;
use crate::nodes::shading;

/// The features it supports, every one held.
type Features = Has<sky::Lit, Has<Textured, Has<Mipped, Nil>>>;

/// The colour of a hit, made with the features `F`: lit, the sky on a miss and the colour times
/// the light on the face's side; unlit, black and the colour as it is. With levels (and the
/// view), the texel of the level the pixel's footprint chooses.
fn colour<S: Set, F: Set>(
    h: &Hit<S>, list: &[materials::Material], f: &F, pics: Option<&Textures>, mips: Option<(&Levels, &View)>,
) -> Rgb {
    let surface = || match (pics, mips) {
        (Some(p), Some((l, v))) => {
            let n = h.part::<Orientation>();
            let d = h.part::<Direction>().map(f64::from);
            let foot = |size| levels::footprint64(size, f64::from(h.t), d, n.map(f64::from), f64::from(v.fov), v.h);
            let side = ray_query::side(n);
            l.texel(p, h.material, side, h.part::<Place>(), foot).unwrap_or_else(|| materials::colour(list, h.material))
        }
        _ => shading::surface(h, list, pics),
    };
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    sky::lit::colour(h.material, lit, |sky| sky, surface, n, |c, _| c)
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
        let view: View = *io.input::<View>(1);
        let mips = io.input_if::<levels::Value>(LEVELS).filter(|_| mr_core::holds::<F, Mipped>()).cloned();
        let mips = mips.as_deref().map(|l| (l, &view));
        shading::run::<S, F>(io, |_, h, list, f, pics| colour::<_, _>(h, list, f, pics, mips))
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl mr_core::PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, PhantomData))
    }
}

/// The input of the levels, after [`shading::ports`].
const LEVELS: usize = 5;

pub fn component() -> Component {
    let mut inputs = shading::ports(crate::edges::the_world::port("lights").reads("lighting.sky"));
    let hits = inputs.remove(0).reads_with(ray_query::DIRECTION, levels::MIP_LEVELS);
    inputs.insert(0, hits);
    inputs.push(levels::port("levels"));
    let mut function = shading::function(vec!["scalar"]);
    function.reads.push(Read::Input { input: LEVELS, how: Access::AtAny });
    crate::featured::by_view(Component {
        inputs,
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![function],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
