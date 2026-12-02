//! The reference query over triangles: each triangle in turn, in `f64`, its plane met where the
//! ray's distance to it along the plane's normal runs out, the point kept if it lies on the
//! inner side of all three edges (edges included); the nearest kept, of equally near ones the
//! first listed. A ray parallel to a triangle's plane (in it too) meets it nowhere. Slow by design
//! and simple enough to trust.
mod known;

use crate::edges::{
    ray_query::{self, Hit, Orient, RayQuery},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Where the ray meets `tri` within `[0, tmax]`, and whether from the side its normal points to.
fn meet(tri: &Triangle, o: V, d: V, tmax: f64) -> Option<(f64, V, bool)> {
    let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
    let n = cross(sub(b, a), sub(c, a));
    let towards = dot(n, d);
    if towards == 0.0 {
        return None;
    }
    let t = dot(n, sub(a, o)) / towards;
    if !(0.0..=tmax).contains(&t) {
        return None;
    }
    let p = [o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]];
    let inside = [(a, b), (b, c), (c, a)].iter().all(|&(from, to)| dot(cross(sub(to, from), sub(p, from)), n) >= 0.0);
    inside.then_some((t, n, towards < 0.0))
}

struct Mesh(triangles::Value);

impl<O: Orient> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let mut best: Option<(f64, V, bool, u16)> = None;
        for tri in self.0.iter() {
            if let Some((t, n, facing)) = meet(tri, o, d, f64::from(tmax))
                && best.is_none_or(|(b, ..)| t < b)
            {
                best = Some((t, n, facing, tri.material));
            }
        }
        best.map(|(t, n, facing, material)| Hit::new(t as f32, ray_query::cell_behind64(o, d, t), material, || triangles::orientation(n, facing)))
    }
}

/// Whether its query's hits hold the orientation.
struct Node(bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris: &triangles::Value = io.input(0);
        ray_query::put(io, 0, self.0, Mesh(tris.clone()));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest triangle along the ray, each tried exactly in f64.",
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "query",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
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
