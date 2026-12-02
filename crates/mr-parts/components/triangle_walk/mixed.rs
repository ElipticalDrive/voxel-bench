//! Case `edge` left free is free of each ray, with planted triangle queries.
use crate::edges::{
    ray_query::{
        self, Hit, Orient, RayQuery,
        mixed::{Resolve, free_of_each_ray, like, resolved},
    },
    triangles,
};
use mr_core::{Component, DynNode, Io, Knobs, Ray};

use super::{V, cross, dot, sub};

/// Triangles met by one of two rules of their edges, closed or open, per ray.
struct Edges(triangles::Value, Resolve);

impl Edges {
    /// The nearest triangle (of equal ones the first) met by `ray`, its edges its own if `closed`.
    fn nearest<O: Orient>(&self, ray: &Ray, tmax: f32, closed: bool) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let mut best: Option<(f64, V, bool, u16)> = None;
        for tri in self.0.iter() {
            let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
            let n = cross(sub(b, a), sub(c, a));
            let towards = dot(n, d);
            let t = dot(n, sub(a, o)) / towards;
            if towards == 0.0 || !(0.0..=f64::from(tmax)).contains(&t) || best.is_some_and(|b| b.0 <= t) {
                continue;
            }
            let p = [0, 1, 2].map(|k| o[k] + t * d[k]);
            let inside = |(from, to)| {
                let side = dot(cross(sub(to, from), sub(p, from)), n);
                side > 0.0 || (closed && side == 0.0)
            };
            if [(a, b), (b, c), (c, a)].into_iter().all(inside) {
                best = Some((t, n, towards < 0.0, tri.material));
            }
        }
        best.map(|(t, n, facing, m)| Hit::new(t as f32, ray_query::cell_behind64(o, d, t), m, || triangles::orientation(n, facing)))
    }
}

impl<O: Orient> RayQuery<O> for Edges {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        resolved(self.1, ray, |mode| self.nearest(ray, tmax, mode == 0))
    }
}

/// A node giving [`Edges`]; whether its hits hold the orientation.
struct Node(Resolve, bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris: &triangles::Value = io.input(0);
        ray_query::put(io, 0, self.1, Edges(tris.clone(), self.0));
    }
}

fn mixed(k: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Mixed, k.output_holds(0, ray_query::ORIENTATION)))
}

fn off(k: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Off, k.output_holds(0, ray_query::ORIENTATION)))
}

fn planted(new: fn(&Knobs) -> Box<dyn DynNode>, mode: &'static str) -> Component {
    like(super::component(), new, "edge", mode)
}

#[test]
fn a_free_edge_allows_each_ray_its_own_mode_and_no_answer_of_none() {
    free_of_each_ray(|| planted(mixed, "any"), [|| planted(mixed, "closed"), || planted(mixed, "open")], || planted(off, "any"));
}
