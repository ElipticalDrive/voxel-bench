//! The reference of joining two ray queries: both asked, the hit with the smaller t kept; of
//! equal t (the corner case `join`) the first query's, the default, or the `second`'s; a miss of one gives the other's answer.
mod known;

use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
    triangles,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The two queries, and whether of equal t the second's hit is kept.
pub struct Both<A, B>(A, B, bool);

impl<O: Set, A: RayQuery<O>, B: RayQuery<O>> RayQuery<O> for Both<A, B> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let hits = [self.0.cast(ray, tmax), self.1.cast(ray, tmax)];
        let mut best: Option<Hit<O>> = None;
        for h in hits.into_iter().flatten() {
            if best.is_none_or(|b| h.t < b.t || (h.t == b.t && self.2)) {
                best = Some(h);
            }
        }
        best
    }
}

/// Whether of equal t the second's hit is kept; the parts its query's hits hold (its inputs then hold it too: it carries them).
pub struct Node(bool, u32);

/// Its query, for scalar code built together (each query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn query<A, B>(node: &Node, first: A, second: B) -> Both<A, B> {
    Both(first, second, node.0)
}

fn run<O: Set>(node: &Node, io: &mut Io) {
    let (a, b) = (ray_query::input::<O>(io, 0), ray_query::input::<O>(io, 1));
    ray_query::give::<O, _>(io, 0, query(node, a, b));
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.1;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        knobs: vec![mr_core::KnobDecl {
            name: "join",
            doc: "of the two queries' hits at equal t: 0 the first's, 1 the second's",
            modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "second" }],
            ..Default::default()
        }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { decides: vec![mr_core::Case { knob: "join", made: &[triangles::CROWDED], ..Default::default() }], ..Default::default() },
        ..Component::new(
            "Reference: of two ray queries' hits the nearer, the first's of equal ones.",
            mr_core::node_maker(|k| Box::new(Node(k.get("join") == 1.0, ray_query::held_out(k, 0)))),
        )
    }
}
