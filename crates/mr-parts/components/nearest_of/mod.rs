//! The reference of joining two ray queries: both asked, the hit with the smaller t kept; of
//! equal t (the corner case `join`) the first query's, the default, or the `second`'s; a miss of one gives the other's answer.
mod known;

use crate::edges::{
    ray_query::{self, Finds, Hit, Members},
    triangles,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The two queries, and whether of equal t the second's hit is kept.
pub struct Both<A, B>(A, B, bool);

impl<A: Finds, B: Finds> Finds for Both<A, B> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let hits = [self.0.find(ray, tmax, none), self.1.find(ray, tmax, none)];
        let mut best: Option<Hit<O>> = None;
        for h in hits.into_iter().flatten() {
            if best.is_none_or(|b| h.t < b.t || (h.t == b.t && self.2)) {
                best = Some(h);
            }
        }
        best
    }
}

/// Whether of equal t the second's hit is kept.
pub struct Node(bool);

/// Its query, for scalar code built together (each query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn query<A, B>(node: &Node, first: A, second: B) -> Both<A, B> {
    Both(first, second, node.0)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (a, b) = (ray_query::input(io, 0), ray_query::input(io, 1));
        ray_query::put(io, 0, query(self, a, b));
    }
}

pub type Is<'s> = crate::nodes::query_pair::QueryPair<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        knobs: vec![mr_core::KnobDecl {
            name: "join",
            default: Some(0.0),
            doc: "of the two queries' hits at equal t: 0 the first's, 1 the second's",
            modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "second" }],
            ..Default::default()
        }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { decides: vec![mr_core::Case { knob: "join", made: &[triangles::CROWDED], ..Default::default() }], ..Default::default() },
        ..Component::new(
            "Reference: of two ray queries' hits the nearer, the first's of equal ones.",
            mr_core::node_maker(|k| Box::new(Node(k.get("join") == 1.0))),
        )
    }
}
