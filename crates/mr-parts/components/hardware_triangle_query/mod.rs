//! Ray queries over a mesh answered by the GPU's hardware ray queries: the device keeps an
//! acceleration structure over the triangles, traverses it and meets the triangles itself, and
//! its nearest hit is the answer: which triangle. The distance `t` is computed from that
//! triangle's corners, as the device's own is off by its rounding even where the ray starts on
//! the triangle.
//! It does not say whose a shared edge is, nor which of two triangles met at one distance is
//! hit, and may leave out a triangle the ray starts on, so all three are free. A hit names the
//! cell just behind its point along the ray (how far, the knob `behind`), and where asked the
//! triangle's orientation as the edge type of triangles states it, the side met told from the
//! corners. The triangles are kept as the node's state, given to the device as words. WGSL
//! alone: the query is the device's.
use crate::edges::{
    ray_query,
    triangles::{self, kept::Kept},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The query in WGSL. Bindings: 0 the triangles, ten words each (their stored form), and the
/// structure over their corners (words 1).
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($corners.1) var $self.scene: acceleration_structure;

",
    crate::edges::triangles::corner_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!(),
    "
// Where the ray meets triangle k, which the device named, from its corners: t, not below 0, and 1
// where met from the side its normal points to, else -1: the sign of the determinant
// triangle_meet divides by, where within its rounding told by triangle_sides. A determinant
// rounded to 0 gives no t: met, the device's, stands.
fn $self.met(k: u32, o: vec3<f32>, d: vec3<f32>, met: f32) -> vec2<f32> {
    let a = $self.corner(k, 0u);
    let b = $self.corner(k, 1u);
    let c = $self.corner(k, 2u);
    let det = triangle_dot(b - a, triangle_cross(d, c - a));
    var facing = det > 0.0;
    if (abs(det) <= triangle_bounds(d, b - a, c - a, o - a).z) {
        let s = triangle_sides(o, d, a, b, c);
        facing = s.x + s.y + s.z > 0;
    }
    var t = met;
    if (det != 0.0) { t = max(triangle_dot(c - a, triangle_cross(o - a, b - a)) * (1.0 / det), 0.0); }
    return vec2<f32>(t, select(-1.0, 1.0, facing));
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var q: ray_query;
    // The device tells triangles by distances of its own rounding, hundreds of steps off where the
    // ray grazes, and may leave out one met at exactly the end: it is asked well past it. Which is
    // within tmax is decided here; past the nearest there is none nearer.
    let past = ray_query_past(tmax * (1.0 + 1.0 / 4096.0));
    rayQueryInitialize(&q, $self.scene, RayDesc(0u, 0xFFu, 0.0, past, ray.origin, ray.dir));
    while (rayQueryProceed(&q)) {}
    let named = rayQueryGetCommittedIntersection(&q);
    if (named.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { return miss; }
    let k = named.primitive_index;
    let m = $self.met(k, ray.origin, ray.dir, named.t);
    if (m.x > tmax) { return miss; }
    return $self.hit(k, ray, m.x, m.y > 0.0, f32($knob.behind));
}
"
);

/// The triangles it was given last, given to the device as words: their stored form, and their
/// corners alone.
#[derive(Default)]
struct Node(Kept);

/// The corners alone, nine `f32` per triangle.
fn corners(tris: &triangles::Value) -> Vec<u32> {
    tris.iter().flat_map(|t| t.corners.into_iter().flatten().map(f32::to_bits)).collect()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert_eq!(f, 0, "its query's only API is wgsl");
        self.0.take(&triangles::input(io, 0));
    }
    fn words_version(&self) -> u64 {
        self.0.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.0.words(), corners(&self.0.tris)]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0.take_words(&words[0]);
    }
}

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION).gives(ray_query::WEIGHTS).gives(ray_query::EXIT)],
        knobs: vec![KnobDecl {
            name: "behind",
            default: Some(ray_query::BEHIND as f64),
            doc: "how far past a hit along the ray, at the least, in units of length, the point naming its cell is taken",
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
                apis: vec!["wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        loss: triangles::LOSS,
        cases: mr_core::Cases {
            // The device states neither whose an edge is, nor which of equally near triangles it
            // keeps, nor whether it meets one the ray starts on.
            keeps: [("edge", "any"), ("overlap", "any"), ("plane", "miss"), ("start", "any")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "The nearest of a mesh's triangles along the ray, traversed and met by the GPU's hardware.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree_mesh::Items;

    /// Over random meshes, the words the structure is built over are the corners of the
    /// triangles kept beside them, triangle by triangle, and taken back they are given again.
    #[test]
    fn the_structures_words_are_the_corners_of_the_triangles_kept() {
        let mut s = 7u64;
        for _ in 0..50 {
            let tris = triangles::Value::random(&mut |m| mr_seeded::next(&mut s) % m);
            let mut node = Node::default();
            node.0.take(&tris);
            let words = node.words();
            assert_eq!(words[1].len(), 9 * tris.len());
            for (stored, corners) in words[0].chunks(10).zip(words[1].chunks(9)) {
                assert_eq!(stored[..9], *corners);
            }
            let mut back = Node::default();
            back.take_words(words.clone());
            assert_eq!(back.words(), words);
        }
    }
}
