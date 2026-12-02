//! Two ray queries as one: each ray asked of both, the nearer hit kept, of equally near ones the
//! first query's (so a world of voxels and a mesh, or any two, are asked as one world by every
//! place that casts rays).
use std::sync::Arc;

use crate::edges::ray_query::{self, Hit, RayQuery};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Join(ray_query::Value, ray_query::Value);

impl RayQuery for Join {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
        let a = self.0.cast(ray, tmax);
        match self.1.cast(ray, tmax) {
            Some(b) if a.is_none_or(|a| b.t < a.t) => Some(b),
            _ => a,
        }
    }
}

const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> Hit {
    let a = $first.cast(ray, tmax);
    let b = $second.cast(ray, tmax);
    if (b.material != 0u && (a.material == 0u || b.t < a.t)) { return b; }
    return a;
}
";

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let a: &ray_query::Value = io.input(0);
        let b: &ray_query::Value = io.input(1);
        io.put::<ray_query::Value>(0, Arc::new(Join(a.clone(), b.clone())));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Two ray queries asked as one: the nearer hit, the first's of equally near ones.",
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |_| Box::new(Node),
        code: vec![("wgsl", WGSL)],
        standing: mr_core::Standing::Technique,
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
