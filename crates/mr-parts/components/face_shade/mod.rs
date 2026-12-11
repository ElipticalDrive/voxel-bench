//! Shading by material and face direction only, by the look the world states: no shadows. Sky
//! where nothing was hit. Without the feature `lighting` (not requested by its view): the
//! material's colour as it is, black on a miss; the port `lights` then does not exist, so
//! nothing need feed it (with the feature, it must be connected). With the feature `textures`
//! (pictures fed on the port `pictures`): the surface's colour is the texel at the place on the
//! side hit where its material has a picture there, in place of the flat colour, lit alike.
use std::marker::PhantomData;

use crate::edges::{
    field,
    the_world::lighting::sky::{self, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Set},
};
use mr_core::{Component, DynNode, Io};
use crate::image::Rgb;
use crate::nodes::shading;

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side; unlit, black and the colour as it is.
#[inline]
fn shade<const H: u32, O: Set, F: Set>(h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let surface = || shading::surface(h, list, pics);
    let n = || h.part::<Orientation>();
    let lit = f.get::<sky::Lit>();
    sky::lit::colour::<H>(h.material, lit, |sky| sky, surface, n, |c, _| c)
}

/// The same per pixel, in WGSL.
const WGSL: &str = shading::wgsl!(
    "vec3<f32>(l.r, l.g, l.b)",
    "c"
);

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F, const H: u32>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set, const H: u32>(
    _: &Node<F, H>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade::<H, _, _>(h, list, &f, pics.map(|p| &**p))
}
ray_query::holdings!(colour<>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: sky::Lit => l: &Lights, textures: Textured => ref pics: Option<&pictures::Value>]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        shading::run::<S, F>(io, |_, h, list, f, pics| shade::<H, _, _>(h, list, f, pics))
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F, H>(self.0, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: shading::ports(sky::lit::port("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting, textures]; const [headroom])),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "Colour from the material, times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| crate::image::pick_formed::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
