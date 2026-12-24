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
    field,
    ray_query::{self, Finds, Held, Hit, Members, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

const WGSL: &str = concat!(
    "
",
    crate::random::hash_wgsl!(),
    "fn $self.r(s: u32, i: u32, k: u32) -> u32 {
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
    return $as.hits.query(h);
}
",
);

pub struct Node {
    seed: u32,
    range: u32,
    aim: bool,
    /// The parts its hits hold.
    held: u32,
}

/// The query's answer along the ray of pixel `px`, for scalar code built together (the query
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<I: Members, O: Members, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    query: &Q,
    (asks, gives): (I, O),
) -> Hit<O> {
    let (ray, tmax) = ray(px[1] * extent[0] + px[0], node.seed, node.range, node.aim);
    query.find(&ray, tmax, asks).map_or(Hit::miss(gives), |h| h.kept_in(gives))
}
ray_query::holdings!(hits<Q: Finds>(node: &Node, px: [u32; 2], extent: [u32; 2], query: &Q)
    -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        Node::run(self, io)
    }
}

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let q = ray_query::input(io, 0);
        let extent = io.extent;
        let out = laid::HitField::from_fn(held, io.extent, io.rows, |px| {
            hits(self, px, extent, &q, (held, held))
        });
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    Component {
        inputs: vec![ray_query::port("query").within(ray_query::CONTACTS, &[("aim", 1.0)]), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![whole("seed", 1.0, "which rays"), whole("range", 12.0, "rays start and aim within this many cells of the origin"), knob("aim", 0.0, "1: rays meet cells where they touch (on faces, through edges and corners)")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "probe")],
        probes: Some(0),
        ..Component::new(
            "Samples a ray query: the hits of random rays.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1), aim: k.get("aim") == 1.0, held: ray_query::held_out(k, 0) })),
        )
    }
}
