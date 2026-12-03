//! A probe of ray queries for the checks of components: one ray per pixel, its hit stored. Its
//! rays are drawn as [`crate::random`] says ([`ray`]): from and towards random points of the box
//! `range` cells each side of the origin, each coordinate made without rounding so the ray is the
//! same in every API, a special ray's on a grid of 1/64 of a cell (some on cell faces). `seed`
//! chooses the rays. With `aim` 1 each ray is made to meet cells where they touch
//! ([`ray_query::CONTACTS`]).
use std::sync::Arc;

use crate::random::ray;

use crate::edges::{
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

const WGSL: &str = "
fn $self.hash(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn $self.r(s: u32, i: u32, k: u32) -> u32 {
    return $self.hash(s ^ (16u * i + k));
}
// random::exact: a whole number of up to 24 bits times 2^-m, no rounding.
fn $self.exact(w: u32, range: u32) -> f32 {
    let m = 23u - (firstLeadingBit(max(range, 1u) - 1u) + 1u);
    let whole = max(range, 1u) << m;
    return f32(i32($self.hash(w) % (2u * whole)) - i32(whole)) * bitcast<f32>((127u - m) << 23u);
}
fn $self.number(w: u32, range: u32, grid: bool) -> f32 {
    if (grid) { return f32(w % (128u * range)) * (1.0 / 64.0) - f32(range); }
    return $self.exact(w, range);
}
fn $self.point(s: u32, i: u32, k: u32, range: u32, grid: bool) -> vec3<f32> {
    return vec3<f32>($self.number($self.r(s, i, k), range, grid), $self.number($self.r(s, i, k + 1u), range, grid), $self.number($self.r(s, i, k + 2u), range, grid));
}
fn $self.hits(px: vec2<u32>, screen: vec2<u32>) -> $type.hits {
    let i = px.y * screen.x + px.x;
    let range = u32($knob.range);
    let s = $self.hash(u32($knob.seed));
    // Special one draw in random::SPECIAL.
    let grid = $self.r(s, i, 8u) % 4u == 0u;
    var origin = $self.point(s, i, 0u, range, grid);
    var aimed = $self.point(s, i, 3u, range, grid);
    if ($knob.aim == 1.0) {
        let c = $self.hash($self.r(s, i, 6u) ^ 0x51ed270bu);
        let a = c / 4u % 3u;
        let b = (c / 4u + 1u) % 3u;
        switch (c % 4u) {
            case 0u: { origin[a] = floor(origin[a]); }
            case 1u: { aimed[a] = floor(aimed[a]); aimed[b] = floor(aimed[b]); }
            case 2u: { origin[a] = floor(origin[a]); aimed[a] = origin[a]; }
            default: { aimed = floor(aimed); }
        }
    }
    var dir = aimed - origin;
    let pick = $self.r(s, i, 6u);
    if (pick % 8u == 0u) {
        dir[pick / 8u % 3u] = 0.0;
    }
    if (all(dir == vec3<f32>(0.0))) {
        dir.y = 1.0;
    }
    let p = $self.r(s, i, 7u);
    var tmax = 1000.0;
    if (p % 4u == 0u && grid) {
        tmax = f32(p / 4u % (64u * range)) * (1.0 / 64.0);
    } else if (p % 4u == 0u) {
        tmax = abs($self.exact($self.r(s, i, 9u), range));
    }
    let h = $query.cast(Ray(origin, dir), tmax);
$holds hits.orientation
    return h;
$else
    return Hit(h.t, h.cx, h.cy, h.cz, h.material);
$end
}
";

pub struct Node {
    seed: u32,
    range: u32,
    aim: bool,
    /// Whether its hits hold the orientation.
    oriented: bool,
}

/// The query's answer along the ray of pixel `px`, for scalar code built together (the query
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<I: Orient, O: Orient, Q: RayQuery<I> + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    query: &Q,
) -> Hit<O> {
    let (ray, tmax) = ray(px[1] * extent[0] + px[0], node.seed, node.range, node.aim);
    query.cast(&ray, tmax).map_or(Hit::MISS, Hit::to)
}
ray_query::holdings!(hits<Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2], query: &Q)
    -> Hit<O>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.oriented { self.run::<Orientation>(io) } else { self.run::<()>(io) }
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let q = ray_query::input::<O>(io, 0);
        let extent = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits::<O, O, _>(self, px, extent, &*q));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Samples a ray query: the hits of random rays.",
        inputs: vec![ray_query::port("query").within(ray_query::CONTACTS, &[("aim", 1.0)]), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![knob("seed", 1.0, "which rays"), knob("range", 12.0, "rays start and aim within this many cells of the origin"), knob("aim", 0.0, "1: rays meet cells where they touch (on faces, through edges and corners)")],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1), aim: k.get("aim") == 1.0, oriented: k.output_holds(0, ray_query::ORIENTATION) })),
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "probe")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
