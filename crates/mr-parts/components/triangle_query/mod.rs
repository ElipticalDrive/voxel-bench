//! Rays against every triangle of a mesh, brute force (Möller and Trumbore: the ray's
//! barycentric coordinates in each triangle, edges included, decided before any division; where
//! one is within its rounding of an edge, decided exactly by [`triangles::sides`]), the nearest
//! kept by the computed t, of equal ones the first listed (so of triangles met at one distance
//! any, as t rounds). A hit names the cell just behind its point along the ray (how far, the knob
//! `behind`), and where asked the triangle's orientation as the edge type of triangles states it. The triangles are kept as the node's state, given to the
//! device as words.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, Element, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The rounding Möller and Trumbore's `u`, `v` and `det - u - v` computed in `f32` may carry at
/// most, from the edges `e1`, `e2` and `s` (`o - a`) as computed: each a sum of products of three
/// numbers each rounded at most a few times (16 rounding steps of `f32` over the sum of the
/// products' sizes: twice what the operations can give), and 2^-120 more for the rounding of
/// numbers too small for `f32`'s normal range.
fn bounds(d: [f32; 3], e1: [f32; 3], e2: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let abs = |v: [f32; 3]| v.map(f32::abs);
    let perm = |a: [f32; 3], b: [f32; 3]| {
        [a[1] * b[2] + a[2] * b[1], a[2] * b[0] + a[0] * b[2], a[0] * b[1] + a[1] * b[0]]
    };
    let (p, q) = (perm(abs(d), abs(e2)), perm(abs(s), abs(e1)));
    let (u, v, det) = (dot(abs(s), p), dot(abs(d), q), dot(abs(e1), p));
    let k = |m: f32| m * (16.0 * f32::EPSILON / 2.0) + f32::from_bits(7 << 23);
    [k(u), k(v), k(det + u + v)]
}

/// What the signs of `u`, `v` and `det - u - v` clear of their rounding tell.
enum Clear {
    /// Two clearly of other signs: outside.
    Out,
    /// All three clearly of this sign: inside.
    In(i32),
    /// Some within its rounding of 0 (or not a number), none against another.
    Unsure,
}

fn clear(x: [f32; 3], bound: [f32; 3]) -> Clear {
    let (pos, neg) = (|k: usize| x[k] > bound[k], |k: usize| x[k] < -bound[k]);
    match ((0..3).any(pos), (0..3).any(neg)) {
        (true, true) => Clear::Out,
        _ if (0..3).all(pos) => Clear::In(1),
        _ if (0..3).all(neg) => Clear::In(-1),
        _ => Clear::Unsure,
    }
}

/// The triangles, and how far past a hit the point naming its cell is taken.
pub struct Mesh(triangles::Value, f32);

impl<O: Set> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin, ray.dir);
        // The nearest so far: t, the triangle, the determinant's sign.
        let mut best: Option<(f32, &Triangle, bool)> = None;
        for tri in self.0.iter() {
            let [a, b, c] = tri.corners;
            let (e1, e2) = (sub(b, a), sub(c, a));
            let p = cross(d, e2);
            let det = dot(e1, p);
            let s = sub(o, a);
            let u = dot(s, p);
            let q = cross(s, e1);
            let v = dot(d, q);
            // Inside by the signs of u, v and det - u - v where each is clear of its rounding,
            // else decided exactly.
            let bound = bounds(d, e1, e2, s);
            let sign = match clear([u, v, det - u - v], bound) {
                Clear::Out => continue,
                Clear::In(sign) => sign,
                Clear::Unsure => match triangles::within(triangles::sides(o, d, tri.corners), true)
                {
                    Some(sign) => sign,
                    None => continue,
                },
            };
            if det == 0.0 {
                continue;
            }
            let t = dot(e2, q) * (1.0 / det);
            if !(t >= 0.0 && t <= tmax) || best.is_some_and(|(b, ..)| b <= t) {
                continue;
            }
            best = Some((t, tri, sign > 0));
        }
        best.map(|(t, tri, facing)| {
            Hit::new(t, ray_query::cell_behind(ray, t, self.1), tri.material).orientation(|| {
                let [a, b, c] = tri.corners;
                triangles::orientation32(cross(sub(b, a), sub(c, a)), facing)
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

fn $self.cross(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
}

fn $self.dot(a: vec3<f32>, b: vec3<f32>) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

// The rounding u, v and det - u - v may carry (bounds in the scalar code).
fn $self.bounds(d: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    let p = $self.perm(abs(d), abs(e2));
    let q = $self.perm(abs(s), abs(e1));
    let u = $self.dot(abs(s), p);
    let v = $self.dot(abs(d), q);
    let det = $self.dot(abs(e1), p);
    let k = 16.0 * 5.9604645e-8;
    let tiny = bitcast<f32>(7u << 23u);
    return vec3<f32>(u * k + tiny, v * k + tiny, (det + u + v) * k + tiny);
}

fn $self.perm(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z + a.z * b.y, a.z * b.x + a.x * b.z, a.x * b.y + a.y * b.x);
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
        let e1 = $self.corner(k, 1u) - a;
        let e2 = $self.corner(k, 2u) - a;
        let p = $self.cross(d, e2);
        let det = $self.dot(e1, p);
        let s = o - a;
        let u = $self.dot(s, p);
        let q = $self.cross(s, e1);
        let v = $self.dot(d, q);
        // As the scalar code: the signs where clear of their rounding, else exact.
        let x = vec3<f32>(u, v, det - u - v);
        let bound = $self.bounds(d, e1, e2, s);
        let pos = x > bound;
        let neg = x < -bound;
        if (any(pos) && any(neg)) { continue; }
        var sign = 0;
        if (all(pos)) {
            sign = 1;
        } else if (all(neg)) {
            sign = -1;
        } else {
            let sides = triangle_sides(o, d, a, $self.corner(k, 1u), $self.corner(k, 2u));
            if (all(sides >= vec3<i32>(0)) && any(sides > vec3<i32>(0))) {
                sign = 1;
            } else if (all(sides <= vec3<i32>(0)) && any(sides < vec3<i32>(0))) {
                sign = -1;
            } else {
                continue;
            }
        }
        if (det == 0.0) { continue; }
        let t = $self.dot(e2, q) * (1.0 / det);
        if (!(t >= 0.0 && t <= tmax) || (best >= 0 && bt <= t)) { continue; }
        best = i32(k);
        bt = t;
        facing = sign > 0;
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    let k = u32(best);
    let cell = $self.cell_behind(ray, bt);
    var h: $type.query;
    h.t = bt; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = $self.tris[10u * k + 9u];
$holds query.orientation
    let a = $self.corner(k, 0u);
    let n = $self.cross($self.corner(k, 1u) - a, $self.corner(k, 2u) - a);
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
