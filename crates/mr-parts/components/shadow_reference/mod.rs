//! The reference of shading with sunlight and shadow rays, per pixel as plainly as it is stated:
//! a miss shows the sky; a hit's colour is the material's colour (as the materials type states
//! it) times the light on the face's side (a hit with no orientation, from inside a cell, as
//! facing up), plus the material's colour times the sun's strength times n . toward where that
//! is above 0 and a ray from the hit point towards the sun meets nothing up to t = 1000. The hit
//! point: the camera's ray for the pixel at the hit's `t`, plus the orientation times 1/1024,
//! per component in that order, each step an f32 one. With the feature `textures` (pictures fed
//! on the port `pictures`): the material's colour is the texel at the place on the side hit
//! where its material has a picture there.
mod known;

use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::Lights,
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Component, DynNode, Io, PickParts, Ray};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};

/// How far the hit point is moved off the face, along its orientation.
const OFFSET: f32 = 1.0 / 1024.0;
/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
    let side = l.side(n);
    let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
    sunlit_shading::added([0, 1, 2].map(|k| c[k] * side), c, n, origin, ls, query)
}

/// The node; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    _: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, ls, query, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        sunlit_shading::run::<S, F>(io, |_, h, ray, i: &Inputs| shade(h, ray, i.list, &i.sky, i.lights, i.query, i.pics));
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
        inputs: sunlit_shading::ports(sunlit_shading::hits(), crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures]))],
        meta: &[("is", "reference"), ("light", "shadowed")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
