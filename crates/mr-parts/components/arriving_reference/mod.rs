//! The reference of the light arriving from other surfaces, as plainly as it is stated ([`Drawn`]'s
//! `arriving`): from the point along the direction [`drawn`] for the pixel and frame, negated where
//! it points behind the surface (n . d < 0), up to 8 times it: the sky where it meets nothing, else
//! what it meets, lit as `sky::sun::lit` states it at p + d t moved off the face ([`oriented`]), each
//! light by its share asked there, one number or with the feature `coloured_shadows` one per colour,
//! bouncing no further. It is stopped by every surface. With the feature `textures` the colour of
//! what it meets is the texel at the place on the side met where its material has a picture there.
mod known;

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

/// The direction drawn for pixel `px` in frame `frame`: s = hash(seed ^ hash(x ^ hash(y ^
/// hash(frame)))), then per component s = hash(s) and the component (s >> 8) / 2^23 - 1.
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    let mut d = [0.0; 3];
    for c in &mut d {
        s = hash(s);
        *c = (s >> 8) as f32 / 8_388_608.0 - 1.0;
    }
    d
}

/// The orientation of a hit at `p` in `cell`: along the axis where `p` lies nearest a bound of
/// the cell (the first of equally near ones), pointing out of it (a bound at distance as near
/// below as above: the lower).
fn oriented(p: [f32; 3], cell: [i32; 3]) -> [f32; 3] {
    let mut best: Option<(f32, usize, f32)> = None;
    for a in 0..3 {
        let below = (p[a] - cell[a] as f32).abs();
        let above = (cell[a] as f32 + 1.0 - p[a]).abs();
        let (far, sign) = if above < below { (above, 1.0) } else { (below, -1.0) };
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, a, sign));
        }
    }
    let (_, a, sign) = best.expect("three axes");
    let mut n = [0.0; 3];
    n[a] = sign;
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
pub struct Drawn<Q, L, F> {
    around: Around<Q, L, F>,
    seed: u32,
    frame: u32,
    faintest: f32,
}

impl<Q: Finds, L: Shares, F: Members> Arriving for Drawn<Q, L, F> {
    fn arriving(&self, p: [f32; 3], n: [f32; 3], px: [u32; 2]) -> [f32; 3] {
        let a = &self.around;
        let mut dir = drawn(self.seed, px, self.frame);
        if n[0] * dir[0] + n[1] * dir[1] + n[2] * dir[2] < 0.0 {
            dir = dir.map(|v| -v);
        }
        let ray = Ray { origin: p, dir };
        let Some(met) = RayQuery::<Plain>::cast(&a.query, &ray, BOUNCE) else { return a.sky.sky };
        let q = sun::at(&ray, met.t);
        let m = oriented(q, met.cell);
        let place = ray_query::place(&ray, met.t, met.cell, m);
        let spot = Spot { material: met.material, side: ray_query::side(m), place, ..Spot::default() };
        let (c, off) = (a.seen().surface(spot, &a.list), sun::point(q, m));
        let share = |which| light_share::per_colour(&a.share, a.features.holds::<Coloured>(), off, which, px);
        sun::lit(c, m, &a.sky, 1.0, &a.lights, off, self.faintest, |which, _, _| share(which)).0
    }
}

/// Its light, for scalar code built together (the query and the shares compiled in where the build
/// gives them as their providers' own values) and its node's own `call` alike.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn arriving<Q: Finds, L: Shares, F: Members>(
    node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L, features: F, pictures: Option<&pictures::Value>,
) -> Drawn<Q, L, F> {
    let around = Around { list: list.clone(), sky: *sky, lights: lights.clone(), query, share, features, pictures: pictures.cloned() };
    Drawn { around, seed: node.seed, frame: node.frame, faintest: node.faintest }
}
crate::featured::featured!(arriving<Q: Finds, L: Shares>(node: &Node, list: &materials::Value, sky: &Lights, lights: &lights::Value, query: Q, share: L) -> Drawn<Q, L, F>;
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
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: along a direction drawn per pixel and frame, turned to the surface's side, what the surface met gives back, each light by its share seen from there; the sky where nothing is met.",
            mr_core::node_maker(|k| {
                Box::new(Node { seed: k.get("seed") as u32, frame: 0, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}

/// Made without some of its features, the node gives the answers of the rest: a share one number
/// without coloured shadows.
#[cfg(test)]
#[test]
fn without_coloured_shadows_a_share_is_one_number() {
    let c = component();
    let new = c.new.clone();
    let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: vec!["coloured_shadows"], ..k.clone() })), ..c };
    for k in known::grey() {
        mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("{e}"));
    }
}
