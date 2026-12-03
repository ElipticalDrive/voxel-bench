//! The reference of joining two ray queries: both asked, the hit with the smaller t kept; of
//! equal t (the corner case `join`) the first query's, the default, or the `second`'s; a miss of one gives the other's answer.
mod known;

use crate::edges::{
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
    triangles,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The two queries, and whether of equal t the second's hit is kept.
struct Both<O: Orient>(ray_query::Value<O>, ray_query::Value<O>, bool);

impl<O: Orient> RayQuery<O> for Both<O> {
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

/// Whether of equal t the second's hit is kept; whether its query's hits hold the orientation (its inputs then hold it too: it carries them).
struct Node(bool, bool);

fn run<O: Orient>(io: &mut Io, second: bool) {
    let (a, b) = (ray_query::input::<O>(io, 0), ray_query::input::<O>(io, 1));
    let q: ray_query::Value<O> = crate::indirect::shared(Both(a, b, second));
    io.put(0, q);
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.1 { run::<Orientation>(io, self.0) } else { run::<()>(io, self.0) }
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: of two ray queries' hits the nearer, the first's of equal ones.",
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        knobs: vec![mr_core::KnobDecl {
            name: "join",
            default: 0.0,
            doc: "of the two queries' hits at equal t: 0 the first's, 1 the second's",
            modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "second" }],
        }],
        functions: vec![FnDecl {
            name: "query",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(k.get("join") == 1.0, k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: mr_core::Cases { decides: vec![mr_core::Case { knob: "join", any: None, made: &[triangles::CROWDED] }], rank: None, keeps: vec![] },
    }
}
