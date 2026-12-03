//! Two ray queries as one: each ray asked of both, the nearer hit kept, of equally near ones the
//! first query's (so a world of voxels and a mesh, or any two, are asked as one world by every
//! place that casts rays).

use crate::edges::ray_query::{self, Hit, Orient, Orientation, RayQuery};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Join<O: Orient>(ray_query::Value<O>, ray_query::Value<O>);

impl<O: Orient> RayQuery<O> for Join<O> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let a = self.0.cast(ray, tmax);
        match self.1.cast(ray, tmax) {
            Some(b) if a.is_none_or(|a| b.t < a.t) => Some(b),
            _ => a,
        }
    }
}

const WGSL: &str = "
$holds query.orientation
fn $self.query.cast(ray: Ray, tmax: f32) -> HitN {
$else
fn $self.query.cast(ray: Ray, tmax: f32) -> Hit {
$end
    let a = $first.cast(ray, tmax);
    let b = $second.cast(ray, tmax);
$holds query.orientation
    if (b.material != 0u && (a.material == 0u || b.t < a.t)) { return b; }
    return a;
$else
    if (b.material != 0u && (a.material == 0u || b.t < a.t)) { return Hit(b.t, b.cx, b.cy, b.cz, b.material); }
    return Hit(a.t, a.cx, a.cy, a.cz, a.material);
$end
}
";

/// Whether its query's hits hold the orientation (its inputs then hold it too: it carries them).
struct Node(bool);

fn run<O: Orient>(io: &mut Io) {
    let (first, second) = (ray_query::input::<O>(io, 0), ray_query::input::<O>(io, 1));
    let q: ray_query::Value<O> = crate::indirect::shared(Join(first, second));
    io.put(0, q);
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<Orientation>(io) } else { run::<()>(io) }
    }
}

pub fn component() -> Component {
    Component {
        doc: "Two ray queries asked as one: the nearer hit, the first's of equally near ones.",
        inputs: vec![ray_query::port("first"), ray_query::port("second")],
        outputs: vec![ray_query::port("query").carries("first").carries("second")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k| Box::new(Node(k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        known: mr_core::known::none,
        cases: mr_core::Cases { decides: vec![], rank: None, keeps: vec![mr_core::Keeps { case: "join", mode: "first", apis: &[] }] },
    }
}
