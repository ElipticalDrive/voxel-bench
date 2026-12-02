//! The reference of joining two ray queries: both asked, the hit with the smaller t kept; of
//! equal t, the first query's; a miss of one gives the other's answer.
mod known;

use std::sync::Arc;

use crate::edges::ray_query::{self, Hit, RayQuery};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Both(ray_query::Value, ray_query::Value);

impl RayQuery for Both {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
        let hits = [self.0.cast(ray, tmax), self.1.cast(ray, tmax)];
        let mut best: Option<Hit> = None;
        for h in hits.into_iter().flatten() {
            if best.is_none_or(|b| h.t < b.t) {
                best = Some(h);
            }
        }
        best
    }
}

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let a: &ray_query::Value = io.input(0);
        let b: &ray_query::Value = io.input(1);
        io.put::<ray_query::Value>(0, Arc::new(Both(a.clone(), b.clone())));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: of two ray queries' hits the nearer, the first's of equal ones.",
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "query",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        standing: mr_core::Standing::Reference,
        known: known::answers,
        cases: Default::default(),
    }
}
