//! The reference query over triangles: each triangle in turn, in `f64`, its plane met where the
//! ray's distance to it along the plane's normal runs out, the point kept if the ray passes on
//! the inner side of all three edges (decided exactly, [`triangles::sides`]); the nearest
//! kept. Slow by design and simple enough to trust.
//! Corner cases: `edge`, whether a point on an edge or corner is the triangle's (`closed`, the
//! default, or `open`; free `any`: the answers of either); `overlap`, which of equally near triangles is hit (the `first`
//! listed, the default, or the `last`; free `any`: each of them); `plane`, a ray in a triangle's plane: it meets
//! it nowhere (`miss`, as the edge type says). Of the answers a free case allows it gives the one
//! of knob `rank`.
mod known;
#[cfg(test)]
mod mixed;

use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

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
pub enum Overlap {
    First,
    Last,
    Any,
}

/// How corner cases are decided.
#[derive(Clone, Copy)]
pub struct Rules {
    /// Whether a triangle's edges are its own: one way, or both where free.
    closed: &'static [bool],
    overlap: Overlap,
    /// Which of the distinct answers allowed.
    rank: usize,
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

pub struct Mesh(triangles::Value, Rules);

impl<O: Set> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let mut answers = vec![];
        for &closed in self.1.closed {
            // The nearest, in the order listed.
            let mut near: Vec<(f64, V, bool, u16)> = vec![];
            for tri in self.0.iter() {
                if let Some((t, n, facing)) = meet(tri, ray, f64::from(tmax), closed)
                    && near.first().is_none_or(|&(b, ..)| t <= b)
                {
                    near.retain(|&(b, ..)| t == b);
                    near.push((t, n, facing, tri.material));
                }
            }
            let hits: Vec<Hit<O>> = near.into_iter().map(|(t, n, facing, material)| Hit::new(t as f32, ray_query::cell_behind64(o, d, t), material).orientation(|| triangles::orientation(n, facing))).collect();
            match self.1.overlap {
                Overlap::First => ray_query::allow(&mut answers, hits.first().copied()),
                Overlap::Last => ray_query::allow(&mut answers, hits.last().copied()),
                Overlap::Any => ray_query::allow_all(&mut answers, &hits),
            }
        }
        ray_query::ranked(&answers, self.1.rank).flatten()
    }
}

/// How corner cases are decided; the parts its query's hits hold.
/// Its query, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn query(node: &Node, triangles: &triangles::Value) -> Mesh {
    Mesh(triangles.clone(), node.0)
}

pub struct Node(Rules, u32);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris: &triangles::Value = io.input(0);
        ray_query::put(io, 0, self.1, query(self, tris));
    }
}

fn rules(k: &mr_core::Knobs) -> Rules {
    let closed: &[bool] = match k.get("edge") {
        0.0 => &[true],
        1.0 => &[false],
        _ => &[true, false],
    };
    let overlap = match k.get("overlap") {
        0.0 => Overlap::First,
        1.0 => Overlap::Last,
        _ => Overlap::Any,
    };
    Rules { closed, overlap, rank: k.get(ray_query::RANK.knob) as usize }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![
            mr_core::KnobDecl {
                name: "edge",
                doc: "a point on an edge or corner: 0 closed (the triangle's), 1 open (not), 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "closed" }, mr_core::Mode { value: 1.0, name: "open" }],
                ..Default::default()
            },
            mr_core::KnobDecl {
                name: "overlap",
                doc: "of equally near triangles: 0 the first listed, 1 the last, 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "last" }],
                ..Default::default()
            },
            mr_core::KnobDecl { name: "plane", doc: "a ray in a triangle's plane: 0 misses it", modes: &[mr_core::Mode { value: 0.0, name: "miss" }], ..Default::default() },
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            decides: vec![
                mr_core::Case { knob: "edge", any: ray_query::any(2.0), made: &[triangles::TOUCHING, ray_query::CONTACTS] },
                mr_core::Case { knob: "overlap", any: ray_query::any(2.0), ..Default::default() },
                mr_core::Case { knob: "plane", ..Default::default() },
            ],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest triangle along the ray, each tried exactly in f64.",
            mr_core::node_maker(|k| Box::new(Node(rules(k), ray_query::held_out(k, 0)))),
        )
    }
}
