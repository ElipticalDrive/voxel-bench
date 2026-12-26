//! The light arriving from other surfaces by one bounce ray: it leaves the point along a direction
//! drawn per pixel and frame from `seed` (each component in [-1, 1), turned to the surface's side),
//! as far as the knob `reach` says in units of it, and brings the shaded colour of what it meets:
//! the sky on a miss, else the material's colour times the light on the face's side plus, per light,
//! times its strength, n . toward and the share of it seen from there, asked of the node giving the
//! shares. What it meets is oriented as the hit states: a cell's face, a triangle's plane. With the
//! feature `textures` (pictures fed on the port `pictures`) the material's colour is the texel at the
//! place on the side hit where it has a picture there (its place: where the bounce ray meets the
//! face, `ray_query::place`), with the feature `mesh_textures` a triangle's at the place the hit states.

use crate::edges::{
    arriving_light::Arriving,
    light_share::{self, Coloured, Shares},
    ray_query::{self, Finds, MeshTextured, Orientation},
    the_world::{lighting::{lights, sky::{knobs, sun, Lights}}, materials::{self, Kept}},
};
use crate::nodes::arriving_lights::{self, Around};
use crate::random::hash;
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The bounce direction of pixel `px` in frame `frame`, before it is turned: each component a
/// multiple of 2^-23 in [-1, 1).
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    [0, 1, 2].map(|_| {
        s = hash(s);
        (s >> 8) as f32 / 8_388_608.0 - 1.0
    })
}

/// The node: its seed, how far its rays go, the frame's number (how many frames `advance` began),
/// how strong a light counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    seed: u32,
    reach: f32,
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

impl<Q: Finds, L: Shares, F: Members> Arriving for Bounce<Q, L, F> {
    #[inline]
    fn arriving(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> [f32; 3] {
        let a = &self.around;
        let e = drawn(self.seed, px, self.frame);
        let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
        let ray = Ray { origin: p, dir };
        let Some(b) = a.met(&ray, self.reach) else { return a.sky.sky };
        let at = sun::at(&ray, b.t);
        let m = b.part::<Orientation>();
        // Along a bounce ray no camera made: read at a point.
        let spot = ray_query::spot_on(&b, &ray, m);
        let (c, from, coloured) = (a.pictures.seen().surface(spot, &a.list), sun::point(at, m), a.features.holds::<Coloured>());
        sun::lit(c, m, &a.sky, 1.0, &a.lights, from, self.faintest, |which, _, _| light_share::per_colour(&a.share, coloured, from, which, px)).0
    }
}

/// Its light, for scalar code built together (the query and the shares compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn arriving<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Kept,
) -> Bounce<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures };
    Bounce { around, seed: node.seed, reach: node.reach, frame: node.frame, faintest: node.faintest }
}
materials::kept_featured!(arriving<Q: Finds, L: Shares>(node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L) -> Bounce<Q, L, F>;
    []; [coloured_shadows: Coloured, mesh_textures: MeshTextured]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return advance(self);
        }
        arriving_lights::run(io, 0, self.features, |list, sky, ls, query, share, pics| arriving(self, list, sky, ls, query, share, self.features, pics));
    }
}

pub type Is<'s> = crate::nodes::arriving_lights::ArrivingLights<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: arriving_lights::ports(),
        outputs: vec![arriving_lights::arriving()],
        knobs: knobs::BOUNCES.to_vec(),
        functions: arriving_lights::functions(vec!["scalar"]),
        code: vec![("scalar", materials::kept_code!("arriving, advance"; []; [coloured_shadows, mesh_textures]))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The shaded colour of what a bounce ray drawn per pixel and frame meets, the sky where it meets nothing.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    seed: k.get("seed") as u32,
                    reach: k.get("reach") as f32,
                    frame: 0,
                    faintest: lights::faintest(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}
