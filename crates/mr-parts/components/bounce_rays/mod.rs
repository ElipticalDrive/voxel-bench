//! The light arriving from other surfaces by one bounce ray: it leaves the point along a direction
//! drawn per pixel and frame from `seed`, as densely as the cosine of its angle to the surface's
//! orientation (`arriving_lights::drawn`), as far as the knob `reach` says, and brings the shaded colour of what it meets:
//! the sky on a miss, else the material's colour times the light on the face's side plus, per light,
//! times its strength, n . toward and the share of it seen from there, asked of the node giving the
//! shares. What it meets is oriented as the hit states: a cell's face, a triangle's plane. With the
//! feature `textures` (pictures fed on the port `pictures`) the material's colour is the texel at the
//! place on the side hit where it has a picture there (its place: where the bounce ray meets the
//! face, `ray_query::place`), with the feature `mesh_textures` a triangle's at the place the hit states.
//! With the feature `transparency` the ray goes on through the surfaces it meets that let light
//! through, up to `layers` of them (a knob), as the camera's does (`ray_query::panes`): each brings
//! its shaded colour, a miss the sky's, times the share it does not let through itself and the
//! shares the ones before it do, nearest first, each step an f32 one. Without it every surface
//! stops the ray.

use crate::edges::{
    arriving_light::Arriving,
    light_share::{self, Coloured, Shares},
    ray_query::{self, Finds, Hit, MeshTextured, Orientation, panes::{layers, layers_knob}},
    the_world::{lighting::{lights, sky::{direct, knobs, Lights}}, materials::{self, Kept, transmission::{self, Transparent}}},
};
use crate::image::Rgb;
use crate::nodes::arriving_lights::{self, Around};
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The node: its seed, how far its rays go, the most surfaces met along one, the frame's number
/// (how many frames `advance` began), how strong a light counts (`lights::faintest`) and the
/// features it is made with.
pub struct Node {
    seed: u32,
    reach: f32,
    layers: u32,
    frame: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// A new frame begins: its bounces drawn anew.
#[inline]
pub fn advance(node: &mut Node) {
    node.frame = node.frame.wrapping_add(1);
}

/// The light one bounce of the frame brings, asked at any point.
pub struct Bounce<Q, L, F> {
    around: Around<Q, L, F>,
    seed: u32,
    reach: f32,
    frame: u32,
    faintest: f32,
}

impl<Q: Finds, L: Shares, F: Members> Bounce<Q, L, F> {
    /// The light the surface met by `ray` as `b` gives back, its lights' shares for pixel `px`.
    #[inline]
    fn given<S: Members>(&self, b: &Hit<S>, ray: &Ray, px: [u32; 2]) -> Rgb {
        let a = &self.around;
        let at = direct::at(ray, b.t);
        let m = b.part::<Orientation>();
        // Along a bounce ray no camera made: read at a point.
        let spot = ray_query::spot_on(b, ray, m);
        let (c, from, coloured) = (a.pictures.seen().surface(spot, &a.list), direct::point(at, m), a.features.holds::<Coloured>());
        direct::lit(c, m, &a.sky, 1.0, &a.lights, from, self.faintest, |which, _, _| light_share::per_colour(&a.share, coloured, from, which, px))
    }
}

impl<Q: Finds, L: Shares, F: Members> Arriving for Bounce<Q, L, F> {
    #[inline]
    fn arriving(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> [f32; 3] {
        let a = &self.around;
        let ray = Ray { origin: p, dir: arriving_lights::drawn(self.seed, px, self.frame, n) };
        if let Some(panes) = a.panes() {
            let gives = |h: &Hit<_>, ray: &Ray| if h.material == 0 { Rgb(a.sky.sky) } else { self.given(h, ray, px) };
            return a.through(&panes, &ray, self.reach, gives);
        }
        a.met(&ray, self.reach).map_or(a.sky.sky, |b| self.given(&b, &ray, px).0)
    }
}

/// Its light, for scalar code built together (the query and the shares compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn arriving<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Kept,
    transmission: Option<&transmission::Value>,
) -> Bounce<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures, transmission: transmission.cloned(), layers: node.layers };
    Bounce { around, seed: node.seed, reach: node.reach, frame: node.frame, faintest: node.faintest }
}
materials::kept_featured!(arriving<Q: Finds, L: Shares>(node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L) -> Bounce<Q, L, F>;
    []; [coloured_shadows: Coloured, mesh_textures: MeshTextured, transparency: Transparent => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return advance(self);
        }
        arriving_lights::run(io, 0, self.features, |list, sky, ls, query, share, pics, through| arriving(self, list, sky, ls, query, share, self.features, pics, through));
    }
}

pub type Is<'s> = crate::nodes::arriving_lights::ArrivingLights<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: arriving_lights::ports(),
        outputs: vec![arriving_lights::arriving()],
        knobs: knobs::BOUNCES.into_iter().chain([layers_knob()]).collect(),
        functions: arriving_lights::functions(vec!["scalar"]),
        code: vec![("scalar", materials::kept_code!("arriving, advance"; []; [coloured_shadows, mesh_textures, transparency]))],
        meta: &[("is", "technique")],
        // Of a ray through surfaces the colours composited front to back in f32: exact where every
        // surface stops a ray.
        loss: mr_core::Loss::RoundingAt(
            &[("cpu", 2)],
            &[
                (mr_core::Departs::Without("transparency"), &[("cpu", 0)]),
                (mr_core::Departs::Without("textures"), &[("cpu", 3)]),
                (mr_core::Departs::Without("fractional_coordinates"), &[("cpu", 3)]),
                (mr_core::Departs::Knob("reach", 1.0), &[("cpu", 2)]),
                (mr_core::Departs::Knob("reach", 1024.0), &[("cpu", 3)]),
                (mr_core::Departs::Knob("layers", 1.0), &[("cpu", 1)]),
                (mr_core::Departs::Knob("layers", 64.0), &[("cpu", 2)]),
            ],
        ),
        ..Component::new(
            "The shaded colour of what a bounce ray drawn per pixel and frame meets, the sky where it meets nothing, with transparency seen through the surfaces letting light through.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    seed: k.get("seed") as u32,
                    reach: k.get("reach") as f32,
                    layers: layers(k),
                    frame: 0,
                    faintest: lights::faintest(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}
