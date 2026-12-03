//! Two ray queries as one: each ray asked of both, the nearer hit kept, of equally near ones the
//! first query's (so a world of voxels and a mesh, or any two, are asked as one world by every
//! place that casts rays).

use crate::edges::ray_query::{self, Hit, Set, RayQuery};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Join<A, B>(A, B);

impl<O: Set, A: RayQuery<O>, B: RayQuery<O>> RayQuery<O> for Join<A, B> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let a = self.0.cast(ray, tmax);
        match self.1.cast(ray, tmax) {
            Some(b) if a.is_none_or(|a| b.t < a.t) => Some(b),
            _ => a,
        }
    }
}

const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let a = $first.cast(ray, tmax);
    let b = $second.cast(ray, tmax);
    if (b.material != 0u && (a.material == 0u || b.t < a.t)) { return $as.query.second(b); }
    return $as.query.first(a);
}
";

/// The parts its query's hits hold (its inputs then hold it too: it carries them).
pub struct Node(u32);

/// Its query, for scalar code built together (each query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<A, B>(_: &Node, first: A, second: B) -> Join<A, B> {
    Join(first, second)
}

fn run<O: Set>(node: &Node, io: &mut Io) {
    let (first, second) = (ray_query::input::<O>(io, 0), ray_query::input::<O>(io, 1));
    ray_query::give::<O, _>(io, 0, cast(node, first, second));
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases { keeps: vec![mr_core::Keeps { case: "join", mode: "first", ..Default::default() }], ..Default::default() },
        ..Component::new(
            "Two ray queries asked as one: the nearer hit, the first's of equally near ones.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
