//! The reference of joining two ray queries: both asked, the hit with the smaller t kept; of
//! equal t, the first query's; a miss of one gives the other's answer.
mod known;

use std::sync::Arc;

use crate::edges::ray_query::{self, Hit, Orient, Orientation, RayQuery};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Both<O: Orient>(ray_query::Value<O>, ray_query::Value<O>);

impl<O: Orient> RayQuery<O> for Both<O> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let hits = [self.0.cast(ray, tmax), self.1.cast(ray, tmax)];
        let mut best: Option<Hit<O>> = None;
        for h in hits.into_iter().flatten() {
            if best.is_none_or(|b| h.t < b.t) {
                best = Some(h);
            }
        }
        best
    }
}

/// Whether its query's hits hold the orientation (its inputs then hold it too: it carries them).
struct Node(bool);

fn run<O: Orient>(io: &mut Io) {
    let q: ray_query::Value<O> = Arc::new(Both(ray_query::input::<O>(io, 0), ray_query::input::<O>(io, 1)));
    io.put(0, q);
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<Orientation>(io) } else { run::<()>(io) }
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: of two ray queries' hits the nearer, the first's of equal ones.",
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "query",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: Default::default(),
    }
}
