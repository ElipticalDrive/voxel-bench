//! Case `edge` left free is free of each ray, with planted triangle queries.
use crate::edges::{
    ray_query::{
        self, Finds, Hit, Members,
        mixed::{Resolve, free_of_each_ray, like, resolved},
    },
    triangles,
};
use mr_core::{Component, DynNode, Io, Knobs, Ray};

use triangles::reference::{V, cross, dot, sub};

/// Triangles met by one of two rules of their edges, closed or open, per ray.
struct Edges(triangles::Value, Resolve);

impl Edges {
    /// The nearest triangle (of equal ones the first) met by `ray`, its edges its own if `closed`.
    fn nearest<O: Members>(&self, ray: &Ray, tmax: f32, closed: bool, none: O) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let mut best: Option<(f64, V, bool, u16, usize)> = None;
        for (i, tri) in self.0.iter().enumerate() {
            let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
            let n = cross(sub(b, a), sub(c, a));
            let towards = dot(n, d);
            let t = dot(n, sub(a, o)) / towards;
            if towards == 0.0 || t < 0.0 || t as f32 > tmax || best.is_some_and(|b| b.0 <= t) {
                continue;
            }
            let p = [0, 1, 2].map(|k| o[k] + t * d[k]);
            let inside = |(from, to)| {
                let side = dot(cross(sub(to, from), sub(p, from)), n);
                side > 0.0 || (closed && side == 0.0)
            };
            if [(a, b), (b, c), (c, a)].into_iter().all(inside) {
                best = Some((t, n, towards < 0.0, tri.material, i));
            }
        }
        best.map(|(t, n, facing, m, i)| {
            let weights = || triangles::reference::weights_of(&self.0[i], i as u32, o, d, t);
            Hit::of(none, t as f32, ray_query::cell_behind64(o, d, t, triangles::reference::into(n, facing)), m).orientation(|| triangles::orientation(n, facing)).with::<ray_query::Weights>(|| weights().into()).with::<ray_query::Exit>(|| t as f32)
        })
    }
}

impl Finds for Edges {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        resolved(self.1, ray, |mode| self.nearest(ray, tmax, mode == 0, none))
    }
}

/// A node giving [`Edges`]; how their contact is resolved.
struct Node(Resolve);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris = &triangles::input(io, 0);
        ray_query::put(io, 0, Edges(tris.clone(), self.0));
    }
}

fn mixed(_: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Mixed))
}

fn off(_: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Off))
}

fn planted(new: fn(&Knobs) -> Box<dyn DynNode>, mode: &'static str) -> Component {
    like(super::component(), new, "edge", mode)
}

#[test]
fn a_free_edge_allows_each_ray_its_own_mode_and_no_answer_of_none() {
    free_of_each_ray::<super::Is<'static>>(|| planted(mixed, "any"), [|| planted(mixed, "closed"), || planted(mixed, "open")], || planted(off, "any"));
}
