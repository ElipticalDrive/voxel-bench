//! Two ray queries as one: each ray asked of both, the nearer hit kept, of equally near ones the
//! first query's (so a world of voxels and a mesh, or any two, are asked as one world by every
//! place that casts rays).

use crate::edges::ray_query::{self, Finds, Hit, Members};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Join<A, B>(A, B);

impl<A: Finds, B: Finds> Finds for Join<A, B> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let a = self.0.find(ray, tmax, none);
        match self.1.find(ray, tmax, none) {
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

/// The join's node.
pub struct Node;

/// Its query, for scalar code built together (each query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<A, B>(_: &Node, first: A, second: B) -> Join<A, B> {
    Join(first, second)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (first, second) = (ray_query::input(io, 0), ray_query::input(io, 1));
        ray_query::put(io, 0, cast(self, first, second));
    }
}

pub type Is<'s> = crate::nodes::query_pair::QueryPair<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases { keeps: vec![mr_core::Keeps { case: "join", mode: "first", ..Default::default() }], ..Default::default() },
        // The queries it asks round on a GPU, itself nothing: over cells by 2 steps, over
        // triangles the distance by 2931 where the ray grazes one, seen on NVIDIA.
        loss: mr_core::Loss::Rounding(&[("gpu", 2931)]),
        ..Component::new(
            "Two ray queries asked as one: the nearer hit, the first's of equally near ones.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
