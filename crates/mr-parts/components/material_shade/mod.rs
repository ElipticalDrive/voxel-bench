//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss. With textures (pictures fed): in place of the
//! flat colour the texel at the place on the side hit, where the material has a picture there.
//! With mip levels too (levels fed): the texel of the level the ray's footprint at the hit
//! chooses (the hit's part `footprint`, read with the feature footprint; without it zero width,
//! level 0), the footprint in `f64` by its definition (`levels::footprint64`); level 0 the
//! nearest texel as without.
mod known;


use crate::edges::{
    field,
    the_world::lighting::sky,
    the_world::materials::{self, levels::{self, Levels, Mipped}, pictures::{Textures, Textured}},
    ray_query::{self, Hit, Orientation, Set},
};
use mr_core::{Members, Access, Component, DynNode, Has, Io, Nil, Read};
use crate::image::Rgb;
use crate::nodes::shading;

/// The features it supports, every one held.
type Features = Has<sky::Lit, Has<Textured, Has<Mipped, Nil>>>;

/// The colour of a hit, made with the features `F`: lit, the sky on a miss and the colour times
/// the light on the face's side; unlit, black and the colour as it is. With levels, the texel of
/// the level the ray's footprint chooses.
fn colour<S: Set, F: Members>(
    h: &Hit<S>, list: &[materials::Material], f: &F, pics: Option<&Textures>, mips: Option<&Levels>,
) -> Rgb {
    let surface = || shading::surface_seen(h, list, pics, mips);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    sky::lit::colour(h.material, lit, |sky| sky, surface, n, |c, _| c)
}

/// The node, made with the features `F`; its field: the parts its hits hold.
struct Node(u32, mr_core::Chosen<Features>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let mips = io.input_if::<levels::Value>(LEVELS).filter(|_| self.1.holds::<Mipped>()).cloned();
        let mips = mips.as_deref();
        shading::run::<S, _>(io, self.1, |_, h, list, f, pics| colour::<_, _>(h, list, f, pics, mips))
    }
}


/// The input of the levels, after [`shading::ports`].
const LEVELS: usize = 5;

pub fn component() -> Component {
    let mut inputs = shading::ports(crate::edges::the_world::port("lights").reads("lighting.sky"));
    let hits = inputs.remove(0).reads_with(ray_query::DIRECTION, levels::MIP_LEVELS);
    let hits = hits.reads_with(ray_query::FOOTPRINT, crate::featured::FOOTPRINT);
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
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_in(k, 0), mr_core::made_with::<Features>(k)))),
        )
    })
}
