//! Rays against every triangle of a mesh, brute force (Möller and Trumbore: the ray's
//! barycentric coordinates in each triangle, edges included, decided before any division; where
//! one is within its rounding of an edge, decided exactly by [`triangles::sides`]), the nearest
//! kept by the computed t, of equal ones the first listed (so of triangles met at one distance
//! any, as t rounds). A hit names the cell just behind its point along the ray (how far, the knob
//! `behind`), and where asked the triangle's orientation as the edge type of triangles states it. The triangles are kept as the node's state, given to the
//! device as words.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
    triangles::{self, Triangle, meet::{self, meet}},
};
use mr_core::{Access, Component, Domain, DynNode, Element, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

/// The triangles, and how far past a hit the point naming its cell is taken.
pub struct Mesh(triangles::Value, f32);

impl<O: Set> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin, ray.dir);
        // The nearest so far: t, the triangle, the side met.
        let mut best: Option<(f32, &Triangle, bool)> = None;
        for tri in self.0.iter() {
            let Some((t, facing)) = meet(tri, o, d, tmax) else { continue };
            if best.is_some_and(|(b, ..)| b <= t) {
                continue;
            }
            best = Some((t, tri, facing));
        }
        best.map(|(t, tri, facing)| {
            Hit::new(t, ray_query::cell_behind(ray, t, self.1), tri.material).orientation(|| {
                triangles::orientation32(meet::normal(tri), facing)
            })
        })
    }
}

/// The same in WGSL. Binding 0: the triangles, ten words each (their stored form).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;

fn $self.corner(k: u32, c: u32) -> vec3<f32> {
    let w = 10u * k + 3u * c;
    return vec3<f32>(bitcast<f32>($self.tris[w]), bitcast<f32>($self.tris[w + 1u]), bitcast<f32>($self.tris[w + 2u]));
}

// The edge type's cell of a hit (ray_query::cell_behind): the point the knob `behind` past it.
fn $self.cell_behind(ray: Ray, t: f32) -> vec3<i32> {
    let d = ray.dir;
    let s = f32($knob.behind) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    return vec3<i32>(floor(ray.origin + d * t + d * s));
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var best = -1;
    var bt = 0.0;
    var facing = false;
    let o = ray.origin;
    let d = ray.dir;
    let count = $len.0 / 10u;
    for (var k = 0u; k < count; k++) {
        let a = $self.corner(k, 0u);
        let m = triangle_meet(a, $self.corner(k, 1u), $self.corner(k, 2u), o, d, tmax);
        if (m.x < 0.0 || (best >= 0 && bt <= m.x)) { continue; }
        best = i32(k);
        bt = m.x;
        facing = m.y > 0.0;
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    let k = u32(best);
    let cell = $self.cell_behind(ray, bt);
    var h: $type.query;
    h.t = bt; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = $self.tris[10u * k + 9u];
$holds query.orientation
    let a = $self.corner(k, 0u);
    let n = triangle_cross($self.corner(k, 1u) - a, $self.corner(k, 2u) - a);
    let m = n / select(-sqrt(n.x * n.x + n.y * n.y + n.z * n.z), sqrt(n.x * n.x + n.y * n.y + n.z * n.z), facing);
    h.nx = m.x; h.ny = m.y; h.nz = m.z;
$end
    return h;
}

";

/// Its query, for scalar code built together and its node's own `call` alike: the triangles
/// it was given last.
#[inline]
pub fn query(node: &Node) -> Mesh {
    Mesh(node.tris.clone(), node.behind)
}

#[derive(Default)]
pub struct Node {
    tris: triangles::Value,
    /// The triangles' stored form, kept by the changes: only the triangles that differ from
    /// the last ones given are written again.
    words: Vec<u32>,
    /// Words written into `words` by changes.
    touched: u64,
    /// How many times the triangles changed.
    version: u64,
    /// The parts its query's hits hold ([`ray_query::held_out`]).
    held: u32,
    /// How far past a hit the point naming its cell is taken.
    behind: f32,
}

impl Node {
    /// The stored form made that of `tris`: the triangles whose words differ from those kept
    /// rewritten in place, the words cut or extended to the new count.
    fn keep(&mut self, tris: &[Triangle]) {
        const W: usize = Triangle::WORDS;
        self.words.truncate(tris.len() * W);
        let mut one = Vec::with_capacity(W);
        for (k, t) in tris.iter().enumerate() {
            one.clear();
            Triangle::write(t, &mut one);
            if let Some(kept) = self.words.get_mut(k * W..(k + 1) * W) {
                // Compared as words: -0 and 0, or two NaNs, are not the same words.
                if *kept == *one {
                    continue;
                }
                kept.copy_from_slice(&one);
            } else {
                self.words.extend_from_slice(&one);
            }
            self.touched += W as u64;
        }
    }

    /// Takes the triangles given, when they differ from the last as words: -0 and 0 differ, two
    /// NaNs of the same bits do not.
    fn take(&mut self, tris: &triangles::Value) {
        let bits = |t: &Triangle| (t.corners.map(|c| c.map(f32::to_bits)), t.material);
        if tris.len() != self.tris.len() || tris.iter().zip(self.tris.iter()).any(|(a, b)| bits(a) != bits(b)) {
            self.keep(tris);
            self.tris = tris.clone();
            self.version += 1;
        }
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let tris: &triangles::Value = io.input(0);
            self.take(tris);
        } else {
            ray_query::put(io, 0, self.held, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.words.clone()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, mut words: Vec<Vec<u32>>) {
        self.tris = words[0].as_chunks::<{ Triangle::WORDS }>().0.iter().map(|w| Triangle::read(w)).collect::<Vec<_>>().into();
        self.words = std::mem::take(&mut words[0]);
        self.words.truncate(self.tris.len() * Triangle::WORDS);
        self.version += 1;
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "behind",
            default: ray_query::BEHIND as f64,
            doc: "how far past a hit along the ray, in units of length, the point naming its cell is taken",
            ..Default::default()
        }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower is hit (of
            // equal ones the first listed).
            keeps: [("edge", "closed"), ("overlap", "any"), ("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "The nearest of a mesh's triangles along the ray, every triangle tried.",
            mr_core::node_maker(|k| Box::new(Node { held: ray_query::held_out(k, 0), behind: k.get("behind") as f32, ..Node::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random sequences of meshes (triangles moved, recoloured, added, removed from the
    /// end or the middle) the words kept are bit for bit those written afresh, and only the
    /// triangles whose place holds another than before are written: ten words each.
    #[test]
    fn kept_words_are_those_written_afresh() {
        let mut s = 5u64;
        for round in 0..200 {
            let mut r = |m: u32| next(&mut s) % m;
            let mut node = Node::default();
            let mut tris: Vec<Triangle> = vec![];
            for _ in 0..20 {
                let old = tris.clone();
                match r(4) {
                    0 => (0..r(5)).for_each(|_| tris.push(Triangle { corners: [[r(9) as f32, -(r(9) as f32), 0.5]; 3], material: 1 + r(3) as u16 })),
                    1 if !tris.is_empty() => {
                        let k = r(tris.len() as u32) as usize;
                        tris.remove(k);
                    }
                    2 if !tris.is_empty() => tris.truncate(r(tris.len() as u32) as usize),
                    _ => {
                        for _ in 0..r(3) {
                            if let Some(t) = tris.get_mut(r(old.len().max(1) as u32) as usize) {
                                t.corners[r(3) as usize][r(3) as usize] += 0.25;
                                t.material = 1 + r(3) as u16;
                            }
                        }
                    }
                }
                let value: triangles::Value = Arc::new(tris.clone());
                let before = node.touched;
                node.take(&value);
                let mut fresh = vec![];
                tris.iter().for_each(|t| Triangle::write(t, &mut fresh));
                assert_eq!(node.words, fresh, "round {round}");
                let differing = (0..tris.len()).filter(|&k| old.get(k) != Some(&tris[k])).count();
                assert_eq!(node.touched - before, (differing * Triangle::WORDS) as u64, "round {round}");
            }
        }
    }

    /// A mesh differing from the last only in the sign of a zero is another: its words differ.
    #[test]
    fn a_mesh_differing_only_in_a_zeros_sign_is_taken() {
        let one = |z: f32| -> triangles::Value { Arc::new(vec![Triangle { corners: [[0.0, 1.0, z], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], material: 1 }]) };
        let mut node = Node::default();
        node.take(&one(0.0));
        let (version, touched) = (node.version, node.touched);
        node.take(&one(0.0));
        assert_eq!((node.version, node.touched), (version, touched));
        node.take(&one(-0.0));
        assert_eq!((node.version, node.touched), (version + 1, touched + Triangle::WORDS as u64));
        assert_eq!(node.words[2], (-0.0f32).to_bits());
    }
}
