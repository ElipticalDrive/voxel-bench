//! The reference of triangles seen through a camera: each pixel's camera ray met with every
//! triangle in turn, in `f64`, up to 1000 along it (the plane met where the ray's distance to
//! it along the plane's normal runs out, the point kept if the ray passes on the inner side of
//! all three edges, decided exactly, [`triangles::sides`]); the nearest kept; a miss where none
//! is met. Seen from both sides; a hit names the cell 1/1024 past its point along the ray and
//! the triangle's orientation turned towards the ray. Slow by design and simple enough to trust.
//! Corner cases (the edge type's, as its ray query's reference states them, the edge type's
//! `overlap` named `tie` as a nearest-wins scatter's): `edge`, whether a point on an edge or
//! corner is the triangle's (`closed`, the default, or `open`; free `any`); `tie`, which of
//! equally near triangles is hit (the `first` listed, the default, or the `last`; free `any`:
//! each of them); `plane`, a ray in a triangle's plane meets it nowhere (`miss`). Of the answers a free case allows it gives the one of knob `rank`.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Set},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Ray, Read, Write};

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Which of equally near triangles is hit.
#[derive(Clone, Copy)]
enum Overlap {
    First,
    Last,
    Any,
}

/// How corner cases are decided, and the parts its hits hold.
pub struct Node {
    /// Whether a triangle's edges are its own: one way, or both where free.
    closed: &'static [bool],
    overlap: Overlap,
    /// Which of the distinct answers allowed.
    rank: usize,
    held: u32,
}

/// Where the ray meets `tri` within `[0, tmax]`, and whether from the side its normal points to:
/// inside decided exactly ([`triangles::sides`]), the distance in `f64`.
fn meet(tri: &Triangle, ray: &Ray, tmax: f64, closed: bool) -> Option<(f64, V, bool)> {
    let sign = triangles::within(triangles::sides(ray.origin, ray.dir, tri.corners), closed)?;
    let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
    let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
    let n = cross(sub(b, a), sub(c, a));
    let towards = dot(n, d);
    if towards == 0.0 {
        return None;
    }
    let t = dot(n, sub(a, o)) / towards;
    (0.0..=tmax).contains(&t).then_some((t, n, sign > 0))
}

/// The nearest triangle along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(node: &Node, px: [u32; 2], screen: [u32; 2], set: &triangles::Value, cam: &C) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
    let mut answers = vec![];
    for &closed in node.closed {
        // The nearest, in the order listed.
        let mut near: Vec<(f64, V, bool, u16)> = vec![];
        for tri in set.iter() {
            if let Some((t, n, facing)) = meet(tri, &ray, 1000.0, closed)
                && near.first().is_none_or(|&(b, ..)| t <= b)
            {
                near.retain(|&(b, ..)| t == b);
                near.push((t, n, facing, tri.material));
            }
        }
        let hits: Vec<Hit<O>> = near
            .into_iter()
            .map(|(t, n, facing, material)| {
                Hit::new(t as f32, ray_query::cell_behind64(o, d, t), material).orientation(|| triangles::orientation(n, facing)).placed(&ray)
            })
            .collect();
        match node.overlap {
            Overlap::First => ray_query::allow(&mut answers, hits.first().copied()),
            Overlap::Last => ray_query::allow(&mut answers, hits.last().copied()),
            Overlap::Any => ray_query::allow_all(&mut answers, &hits),
        }
    }
    ray_query::ranked(&answers, node.rank).flatten().unwrap_or(Hit::MISS)
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2],
    set: &triangles::Value, cam: &C) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let set: &triangles::Value = io.input(0);
        let cam: &camera::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, set, &**cam));
        io.put::<field::Value<Hit<S>>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

fn node(k: &mr_core::Knobs) -> Node {
    let closed: &[bool] = match k.get("edge") {
        0.0 => &[true],
        1.0 => &[false],
        _ => &[true, false],
    };
    let overlap = match k.get("tie") {
        0.0 => Overlap::First,
        1.0 => Overlap::Last,
        _ => Overlap::Any,
    };
    Node { closed, overlap, rank: k.get(ray_query::RANK.knob) as usize, held: ray_query::held_out(k, 0) }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION).gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        knobs: vec![
            mr_core::KnobDecl {
                name: "edge",
                doc: "a point on an edge or corner: 0 closed (the triangle's), 1 open (not), 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "closed" }, mr_core::Mode { value: 1.0, name: "open" }],
                ..Default::default()
            },
            mr_core::KnobDecl {
                name: "tie",
                doc: "of equally near triangles: 0 the first listed, 1 the last, 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "last" }],
                ..Default::default()
            },
            mr_core::KnobDecl { name: "plane", doc: "a ray in a triangle's plane: 0 misses it", modes: &[mr_core::Mode { value: 0.0, name: "miss" }], ..Default::default() },
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            decides: vec![
                // No values are made for `edge`: no camera of the library is known to send its rays
                // through triangles' edges (touching triangles and a camera between cells do not).
                mr_core::Case { knob: "edge", any: ray_query::any(2.0), ..Default::default() },
                mr_core::Case { knob: "tie", any: ray_query::any(2.0), ..Default::default() },
                mr_core::Case { knob: "plane", ..Default::default() },
            ],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest triangle along each pixel's camera ray, each tried exactly in f64.",
            mr_core::node_maker(|k| Box::new(node(k))),
        )
    }
}
