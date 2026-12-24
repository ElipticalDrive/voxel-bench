//! Rays against every triangle of a mesh, brute force (Möller and Trumbore: the ray's
//! barycentric coordinates in each triangle, edges included, decided before any division; where
//! one is within its rounding of an edge, decided exactly by [`triangles::sides`]), the nearest
//! kept by the computed t, of equal ones the first listed (so of triangles met at one distance
//! any, as t rounds). A hit names the cell just behind its point along the ray (how far, the knob
//! `behind`), and where asked the triangle's orientation as the edge type of triangles states it. The triangles are kept as the node's state, given to the
//! device as words.
use crate::edges::{
    ray_query::{self, Finds, Hit, Members},
    triangles,
};
use crate::tree_mesh::{Items, Nearest};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

/// The triangles, and how far past a hit the point naming its cell is taken.
pub struct Mesh(triangles::Value, f32);

impl Finds for Mesh {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let mut best = Nearest::default();
        for i in 0..self.0.len() as u32 {
            best.offer(&self.0, i, ray.origin, ray.dir, tmax);
        }
        ray_query::trees::hit(&self.0, ray, self.1, best.0, none).map(ray_query::trees::thin)
    }
}

/// The same in WGSL. Binding 0: the triangles, ten words each (their stored form).
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;

",
    crate::edges::triangles::corner_wgsl!(),
    "
",
    crate::edges::triangles::meet_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!(),
    "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var best = -1;
    var bt = 0.0;
    var facing = false;
    let o = ray.origin;
    let d = ray.dir;
    let count = $len.0 / 10u;
    for (var k = 0u; k < count; k++) {
        _ = triangle_offer(k, $self.meet(k, o, d, tmax), &best, &bt, &facing);
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    return $self.hit(u32(best), ray, bt, facing, f32($knob.behind));
}

"
);

/// Its query, for scalar code built together and its node's own `call` alike: the triangles
/// it was given last.
#[inline]
pub fn query(node: &Node) -> Mesh {
    Mesh(node.tris.clone(), node.behind)
}

#[derive(Default)]
pub struct Node {
    tris: triangles::Value,
    /// How many times the triangles changed.
    version: u64,
    /// How far past a hit the point naming its cell is taken.
    behind: f32,
}

impl Node {
    /// Takes the triangles given, when they are not those held word for word ([`Items::same`]).
    fn take(&mut self, tris: &triangles::Value) {
        if !self.tris.same(tris) {
            self.tris = tris.clone();
            self.version += 1;
        }
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.take(&triangles::input(io, 0));
        } else {
            ray_query::put(io, 0, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.tris.words()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.tris = Items::read(&words[0]);
        self.version += 1;
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION).gives(ray_query::WEIGHTS).gives(ray_query::EXIT)],
        knobs: vec![KnobDecl {
            name: "behind",
            default: ray_query::BEHIND as f64,
            doc: "how far past a hit along the ray, in units of length, the point naming its cell is taken",
            ..Default::default()
        }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "technique")],
        loss: triangles::LOSS,
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower is hit (of
            // equal ones the first listed).
            keeps: [("edge", "closed"), ("overlap", "any"), ("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "The nearest of a mesh's triangles along the ray, every triangle tried.",
            mr_core::node_maker(|k| Box::new(Node { behind: k.get("behind") as f32, ..Node::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::triangles::Triangle;
    use super::*;
    use std::sync::Arc;

    /// A mesh differing from the last only in the sign of a zero is another: its words differ.
    #[test]
    fn a_mesh_differing_only_in_a_zeros_sign_is_taken() {
        let one = |z: f32| -> triangles::Value { Arc::new(vec![Triangle { corners: [[0.0, 1.0, z], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], material: 1, parts: crate::edges::triangles::none() }]) };
        let mut node = Node::default();
        node.take(&one(0.0));
        let version = node.version;
        node.take(&one(0.0));
        assert_eq!(node.version, version);
        node.take(&one(-0.0));
        assert_eq!(node.version, version + 1);
        assert_eq!(node.words()[0][2], (-0.0f32).to_bits());
    }
}
