//! The light arriving from other surfaces by one bounce ray: it leaves the point along a direction
//! drawn per pixel and frame from `seed` (each component in [-1, 1), turned to the surface's side),
//! reaching t = 8 in units of it, and brings the shaded colour of what it meets: the sky on a miss,
//! else the material's colour times the light on the face's side plus, per light, times its
//! strength, n . toward and the share of it seen from there, asked of the node giving the shares.
//! The face of the hit it meets: the axis along which that hit's point lies nearest a bound of its
//! cell (the first of equally near ones), pointing out of the cell. With the feature `textures`
//! (pictures fed on the port `pictures`) the material's colour is the texel at the place on the side
//! hit where it has a picture there (its place: where the bounce ray meets the face given it,
//! `ray_query::place`).

use crate::edges::{
    arriving_light::Arriving,
    light_share::{self, Coloured, Shares},
    ray_query::{self, Finds, Plain, RayQuery},
    the_world::{lighting::{lights, sky::{knobs, sun, Lights}}, materials::{self, pictures::{self, Textured}}},
};
use crate::nodes::arriving_lights::{self, Around};
use crate::random::hash;
use crate::spot::Spot;
use mr_core::{Component, DynNode, Io, Members, Ray};

/// How far a bounce ray goes, in units of its direction.
const BOUNCE: f32 = 8.0;

/// The bounce direction of pixel `px` in frame `frame`, before it is turned: each component a
/// multiple of 2^-23 in [-1, 1).
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    [0, 1, 2].map(|_| {
        s = hash(s);
        (s >> 8) as f32 / 8_388_608.0 - 1.0
    })
}

/// The orientation of a hit at `p` in `cell`: along the axis where `p` is nearest a bound of
/// the cell, pointing out of it.
fn face(p: [f32; 3], cell: [i32; 3]) -> [f32; 3] {
    let near = |a: usize| {
        let (low, high) = (p[a] - cell[a] as f32, cell[a] as f32 + 1.0 - p[a]);
        (low.abs().min(high.abs()), if high.abs() < low.abs() { 1.0 } else { -1.0 })
    };
    let mut axis = 0;
    for a in 1..3 {
        if near(a).0 < near(axis).0 {
            axis = a;
        }
    }
    let mut n = [0.0; 3];
    n[axis] = near(axis).1;
    n
}

/// The node: its seed, the frame's number (how many frames `advance` began), how strong a light
/// counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    seed: u32,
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
        let Some(b) = RayQuery::<Plain>::cast(&a.query, &ray, BOUNCE) else { return a.sky.sky };
        let at = sun::at(&ray, b.t);
        let m = face(at, b.cell);
        // Along a bounce ray no camera made: read at a point.
        let place = ray_query::place(&ray, b.t, b.cell, m);
        let spot = Spot { material: b.material, side: ray_query::side(m), place, ..Spot::default() };
        let (c, from, coloured) = (a.seen().surface(spot, &a.list), sun::point(at, m), a.features.holds::<Coloured>());
        sun::lit(c, m, &a.sky, 1.0, &a.lights, from, self.faintest, |which, _, _| light_share::per_colour(&a.share, coloured, from, which, px)).0
    }
}

/// Its light, for scalar code built together (the query and the shares compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn arriving<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Option<&pictures::Value>,
) -> Bounce<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures: pictures.cloned() };
    Bounce { around, seed: node.seed, frame: node.frame, faintest: node.faintest }
}
crate::featured::featured!(arriving<Q: Finds, L: Shares>(node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L) -> Bounce<Q, L, F>;
    [textures: Textured => ref pictures: &pictures::Value, coloured_shadows: Coloured]; open);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return advance(self);
        }
        arriving_lights::run(io, self.features, |list, sky, ls, query, share, pics| arriving(self, list, sky, ls, query, share, self.features, pics));
    }
}

pub type Is<'s> = crate::nodes::arriving_lights::ArrivingLights<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: arriving_lights::ports(),
        outputs: vec![arriving_lights::arriving()],
        knobs: knobs::BOUNCES.to_vec(),
        functions: arriving_lights::functions(vec!["scalar"]),
        code: vec![("scalar", crate::featured::featured_code!("arriving, advance"; [textures, coloured_shadows]))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The shaded colour of what a bounce ray drawn per pixel and frame meets, the sky where it meets nothing.",
            mr_core::node_maker(|k| {
                Box::new(Node { seed: k.get("seed") as u32, frame: 0, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
