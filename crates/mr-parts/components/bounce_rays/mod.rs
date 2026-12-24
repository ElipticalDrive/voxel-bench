//! Shading with sunlight, one shadow ray and, with the feature `bounces`, one diffuse bounce
//! per hit: a miss shows the sky; a hit's colour is the material's colour times the light on
//! the face's side, plus per light the material's colour times its strength times n . toward where
//! that is above 0 and a ray from the hit point towards it meets nothing before it,
//! plus the material's colour times the shaded colour of what a bounce ray meets: the sky on a
//! miss, else the same ambient and direct terms of the hit it meets. The bounce ray leaves the
//! hit point along a direction drawn per pixel and frame from `seed` (each component in [-1, 1),
//! turned to the face's side), reaching t = 8 in units of it. The face of the hit it meets: the
//! axis along which that hit's point lies nearest a bound of its cell (the first of equally
//! near ones), pointing out of the cell. The hit point: the ray at the hit's `t`, plus the
//! orientation times 1/1024. Scalar, by its node object (its query read as one of plain hits)
//! and built together by its element function (per holding of its hits and of its query).
//! With the feature `textures` (pictures fed on the port `pictures`): a material's colour is
//! the texel at the place on the side hit where it has a picture there, for the bounce ray's
//! hit too (its place: where the bounce ray meets the face given it, `ray_query::place`).
//! Without the feature `bounces`: the ambient and direct terms alone, no bounce ray cast.

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials,
    ray_query::{self, Hit, Orientation, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::featured::BOUNCES;
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Bounced, Inputs};
use crate::random::hash;
use crate::spot::Spot;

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

/// The ambient and direct terms of a hit of material `material` at `at` (before the offset)
/// oriented `n`, its point moved off the face, and that point.
fn lit<I: Set, Q: RayQuery<I> + ?Sized>(c: [f32; 3], at: [f32; 3], n: [f32; 3], l: &Lights, ls: &[Light], faintest: f32, query: &Q) -> (Rgb, [f32; 3]) {
    let origin = sun::point(at, n);
    (sun::lit(c, n, l, 1.0, ls, origin, faintest, |_, li, d| [sunlit_shading::shadow(query, origin, li, d); 3]), origin)
}

/// The colour of hit `h`, met along `ray` at pixel `px`, its bounce drawn for `seed` and
/// `frame` where `bounced`, of a query of hits holding `I` (none of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, px: [u32; 2], bounced: bool, seed: u32, frame: u32, list: &[materials::Material], l: &Lights, ls: &[Light], faintest: f32, query: &Q, seen: materials::Seen) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = seen.surface(h, list);
    let (own, origin) = lit(c, sun::at(ray, h.t), n, l, ls, faintest, query);
    if !bounced {
        return own;
    }
    let e = drawn(seed, px, frame);
    let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
    let brought = match query.cast(&Ray { origin, dir }, BOUNCE) {
        None => l.sky,
        Some(b) => {
            let p = [0, 1, 2].map(|k| origin[k] + dir[k] * b.t);
            let m = face(p, b.cell);
            // Along a bounce ray no camera made: read at a point.
            let place = ray_query::place(&Ray { origin, dir }, b.t, b.cell, m);
            let at = Spot { material: b.material, side: ray_query::side(m), place, ..Spot::default() };
            *lit(seen.surface(at, list), p, m, l, ls, faintest, query).0
        }
    };
    Rgb([0, 1, 2].map(|k| own[k] + c[k] * brought[k]))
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

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Members, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Members>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    f: F,
    seen: materials::Seen,
) -> Rgb {
    Rgb(shade(h, &cam.ray(px, extent), px, f.holds::<Bounced>(), node.seed, node.frame, list, l, ls, node.faintest, query, seen).0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [bounces: Bounced]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            advance(self);
        } else {
            let (seed, frame, bounced) = (self.seed, self.frame, self.features.holds::<Bounced>());
            sunlit_shading::run(io, self.features, |px, h, ray, i: &Inputs| shade(h, ray, px, bounced, seed, frame, i.list, &i.sky, i.lights, self.faintest, i.query, i.seen));
        }
    }
}

pub type Is<'s> = crate::nodes::sunlit_shading::SunlitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports(sunlit_shading::hits(), sunlit_shading::effect(sky::lit::port("sky"), BOUNCES)),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: sky::knobs::BOUNCES.to_vec(),
        functions: sunlit_shading::drawing(sunlit_shading::function(vec!["scalar"])),
        code: vec![("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", ["advance"], "hits", "query"); []; [bounces]))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing, plus (with bounces) times the shaded colour of what a bounce ray drawn per pixel and frame meets; sky on a miss.",
            mr_core::node_maker(|k| {
                let node = Node { seed: k.get("seed") as u32, frame: 0, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) };
                Box::new(node)
            }),
        )
    })
}
