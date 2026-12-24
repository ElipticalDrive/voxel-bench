//! The reference query over triangles: each triangle in turn, in `f64`, its plane met where the
//! ray's distance to it along the plane's normal runs out, the point kept if the ray passes on
//! the inner side of all three edges (decided exactly, [`triangles::sides`]); the nearest
//! kept. Slow by design and simple enough to trust.
//! Corner cases: `edge`, whether a point on an edge or corner is the triangle's (`closed`, the
//! default, or `open`; free `any`: the answers of either); `overlap`, which of equally near triangles is hit (the `first`
//! listed, the default, or the `last`; free `any`: each of them); `plane`, a ray in a triangle's plane: it meets
//! it nowhere (`miss`, as the edge type says); `start`, a triangle the ray starts on, so that its
//! `t` is 0: met there (`met`, the default) or left out, what lies behind it hit (`missed`; free
//! `any`: the answers of either). Of the answers a free case allows it gives the one of knob
//! `rank`.
mod known;
#[cfg(test)]
mod mixed;

use crate::edges::{
    ray_query::{self, Finds, Hit, Members},
    triangles::{self, reference::{self, Rules}},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Mesh(triangles::Value, Rules);

impl Finds for Mesh {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let hit = |t, n, facing, i| {
            let tri = &self.0[i as usize];
            let hit = Hit::of(none, t as f32, ray_query::cell_behind64(o, d, t), tri.material);
            hit.orientation(|| triangles::orientation(n, facing))
                .with::<ray_query::Weights>(|| reference::weights_of(tri, i, o, d, t).into())
                .with::<ray_query::Exit>(|| t as f32)
        };
        reference::nearest(&self.0, ray, f64::from(tmax), &self.1, hit, ray_query::allow_all)
    }
}

/// How corner cases are decided.
/// Its query, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn query(node: &Node, triangles: &triangles::Value) -> Mesh {
    Mesh(triangles.clone(), node.0)
}

pub struct Node(Rules);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris = &triangles::input(io, 0);
        ray_query::put(io, 0, query(self, tris));
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION).gives(ray_query::WEIGHTS).gives(ray_query::EXIT)],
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
            mr_core::KnobDecl {
                name: "start",
                doc: "a triangle the ray starts on (t = 0): 0 met, 1 missed (what is behind it hit), 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "met" }, mr_core::Mode { value: 1.0, name: "missed" }],
                ..Default::default()
            },
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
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
                // The rays made for `edge` start on triangles too: none are made for it again.
                mr_core::Case { knob: "start", any: ray_query::any(2.0), ..Default::default() },
            ],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest triangle along the ray, each tried exactly in f64.",
            mr_core::node_maker(|k| Box::new(Node(Rules::of(k, "overlap", ray_query::RANK.knob).starting(k.get("start"))))),
        )
    }
}

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
