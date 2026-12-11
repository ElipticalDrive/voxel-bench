//! Shading with sunlight and one shadow ray per hit: a miss shows the sky; a hit's colour is the
//! material's colour times the light on the face's side, plus the material's colour times the
//! sun's strength times n . toward where that is above 0 and a ray from the hit point towards
//! the sun meets nothing up to t = 1000. The hit point: the camera's ray for the pixel at the
//! hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query read as
//! one of plain hits) and built together by its element function (per holding of its hits and
//! of its query); WGSL calling the query as primary rays do. With the feature `textures`
//! (pictures fed on the port `pictures`): the material's colour is the texel at the place on
//! the side hit where its material has a picture there.
use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field,
    the_world::lighting::{lights, sky::{self, Lights}},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, RayQuery, Set},
};
use crate::nodes::sunlit_shading::{self, Inputs};
use mr_core::{Component, DynNode, Io, Ray};
use crate::image::Rgb;

/// The colour of hit `h`, met along `ray` ([`sunlit_shading::shadowed`]).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[lights::Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    sunlit_shading::shadowed(h, ray, list, l, ls, query, pics)
}

/// The same per pixel, in WGSL: the side's light unoccluded, each light seen by one ray.
const WGSL: &str = concat!(
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 { return $self.shadow(origin, l, d); }
"
);

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F, const H: u32>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value;
/// made with the features `F` (given last).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set, const H: u32>(
    _: &Node<F, H>,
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
    Rgb::at::<H>(shade(h, &cam.ray(px, extent), list, l, ls, query, pics.map(|p| &**p)).0)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        sunlit_shading::run::<S, F, H>(io, |_, h, ray, i: &Inputs| shade(h, ray, i.list, &i.sky, i.lights, i.query, i.pics));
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
        inputs: sunlit_shading::ports(sunlit_shading::hits(), sky::lit::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures]; const [headroom])),
        ],
        meta: &[("is", "technique"), ("light", "shadowed")],
        // Rounding: exact on the CPU; on a GPU the hit point rounds otherwise (the camera's ray
        // and the query's t by another formula), which a point light's inverse-square term
        // amplifies: 105 steps seen (light_mix, NVIDIA), 172 on llvmpipe, a direction light's
        // term exact.
        loss: mr_core::Loss::Rounding(&[("cpu", 0), ("gpu", 172)]),
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| crate::image::pick_formed::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
