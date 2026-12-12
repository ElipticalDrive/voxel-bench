//! The reference of shading with sunlight seen through a uniform medium lit by the sun (subtype
//! `light` `medium`), its own march in f64: the surface's colour c as `sky::sun::shade`
//! states it with one shadow ray (the sky on a miss); L the hit's t, or 128 on a miss; the pixel
//! c exp(-density L) plus, per light, its strength (at the ray's middle, L / 2) times the sum,
//! over the parts i of `steps` equal parts of the ray whose middle sees the light, of exp(-density L i / steps) - exp(-density L
//! (i + 1) / steps), every term in f64, rounded to f32 once at the end. A part's middle, the
//! ray at L (i + 1/2) / steps, is computed in f64 and rounded to f32 as its shadow ray is cast
//! (one ray towards the light meeting nothing before it). It takes the technique's own parts,
//! so its score shows rounding (and a shadow ray's start rounded otherwise flipping where it
//! grazes an edge), nothing of the march's sampling: that the in-scattered light sums to the
//! closed form 1 - exp(-density L) where the whole ray sees the sun is its unit test's.
mod known;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Component, DynNode, Io, Ray};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};

/// How far the medium reaches along a ray meeting nothing.
const FAR: f64 = 128.0;
/// The most parts of a ray.
const MOST: u32 = 32;

/// The share of the light scattered into `ray` of length `length` through a medium of
/// `density`, by the parts of `steps` whose middle sees `light` by one shadow ray, in f64.
#[allow(clippy::too_many_arguments)]
fn scattered<I: Set, Q: RayQuery<I> + ?Sized>(ray: &Ray, length: f64, density: f64, steps: u32, light: &Light, query: &Q) -> f64 {
    let n = f64::from(steps);
    let left = |s: f64| (-density * length * s / n).exp();
    (0..steps)
        .filter(|&i| {
            let m = length * (f64::from(i) + 0.5) / n;
            let origin = [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * m) as f32);
            sunlit_shading::shadow(query, origin, light, lights::toward(light, origin)) == 1.0
        })
        .map(|i| left(f64::from(i)) - left(f64::from(i + 1)))
        .sum()
}

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read), seen through the medium of `node`.
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F, const H: u32>(
    h: &Hit<S>, ray: &Ray, node: &Node<F, H>, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    let (c, length) = if h.material == 0 {
        (Rgb(l.sky), FAR)
    } else {
        let n = h.part::<Orientation>();
        let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
        (sun::shade(c, n, h.t, ray, l, ls, |o, li, d| sunlit_shading::shadow(query, o, li, d)), f64::from(h.t))
    };
    let density = f64::from(node.density);
    if density == 0.0 {
        return c;
    }
    let kept = (-density * length).exp();
    let middle = [0, 1, 2].map(|k| (f64::from(ray.origin[k]) + f64::from(ray.dir[k]) * length * 0.5) as f32);
    let mut out = c.map(|ck| f64::from(ck) * kept);
    for li in ls {
        let s = scattered(ray, length, density, node.steps, li, query);
        let strength = lights::strength(li, middle);
        (0..3).for_each(|k| out[k] += f64::from(strength[k]) * s);
    }
    Rgb(out.map(|x| x as f32))
}

/// The node: the parts its hits hold, the medium's density and the parts of a ray.
pub struct Node<F, const H: u32> {
    held: u32,
    density: f32,
    steps: u32,
    features: PhantomData<F>,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set, const H: u32>(
    node: &Node<F, H>,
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
    Rgb::at::<H>(shade(h, &cam.ray(px, extent), node, list, l, ls, query, pics.map(|p| &**p)).0)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let node = &*self;
        sunlit_shading::run::<S, F, H>(io, |_, h, ray, i: &Inputs| shade(h, ray, node, i.list, &i.sky, i.lights, i.query, i.pics));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<(), 0>);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        let Node { held, density, steps, .. } = self.0;
        Box::new(Node::<F, H> { held, density, steps, features: PhantomData })
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports(sunlit_shading::hits(), crate::edges::the_world::port("sky").reads("lighting.sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![
                        ("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures]; const [headroom])),
        ],
        meta: &[("is", "reference"), ("light", "seen_through")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, its own march in f64: the surface as one shadow ray shows it, seen through a uniform medium: times exp(-density t), plus the sun's strength times the shares of 1 - exp(-density t) of the ray's parts whose middle sees the sun; sky on a miss, through the medium up to a far distance.",
            mr_core::node_maker(|k| {
                let density = (k.get("density") as f32).max(0.0);
                crate::image::pick_formed::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), density, steps: (k.get("steps") as u32).clamp(1, MOST), features: PhantomData }))
            }),
        )
    })
}
