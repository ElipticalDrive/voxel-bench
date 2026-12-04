//! Rays against a mesh through a four-wide bounding volume hierarchy ([`tree`], Dammertz et al.
//! 2008): the binary tree over the triangles' boxes collapsed so each node holds up to four
//! children, tested together whenever the triangles change, walked per ray with a stack, the
//! entered children pushed far to near, those entered past the nearest hit so far passed by. Each triangle a leaf holds is met as the brute
//! force query meets it (Möller and Trumbore: the ray's barycentric coordinates, edges
//! included, decided before any division; where one is within its rounding of an edge, decided
//! exactly by [`triangles::sides`]); the nearest kept by the computed t, of equal ones the first
//! listed, so it answers as trying every triangle does. A hit names the cell just behind its
//! point along the ray (how far, the knob `behind`), and where asked the triangle's orientation.
//! The triangles, the tree's nodes and the leaves' order are kept as the node's state, given to
//! the device as words.
mod tree;

use crate::edges::{
    ray_query::{self, Hit, RayQuery, Set},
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

/// Where the ray from `o` along `d` meets `tri` within `[0, tmax]`: t, and whether from the
/// side its normal points to.
fn meet(tri: &Triangle, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
    let [a, b, c] = tri.corners;
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    let s = sub(o, a);
    let u = dot(s, p);
    let q = cross(s, e1);
    let v = dot(d, q);
    // Inside by the signs of u, v and det - u - v where each is clear of its rounding, else
    // decided exactly.
    let (x, bound) = ([u, v, det - u - v], bounds(d, e1, e2, s));
    let (pos, neg) = (|k: usize| x[k] > bound[k], |k: usize| x[k] < -bound[k]);
    let sign = match ((0..3).any(pos), (0..3).any(neg)) {
        (true, true) => return None,
        _ if (0..3).all(pos) => 1,
        _ if (0..3).all(neg) => -1,
        _ => triangles::within(triangles::sides(o, d, tri.corners), true)?,
    };
    if det == 0.0 {
        return None;
    }
    let t = dot(e2, q) * (1.0 / det);
    (t >= 0.0 && t <= tmax).then_some((t, sign > 0))
}

/// The triangles, the tree over them, and how far past a hit the point naming its cell is taken.
pub struct Mesh(triangles::Value, std::sync::Arc<tree::Tree>, f32);

impl<O: Set> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin, ray.dir);
        // The nearest so far: t, the triangle's index, the side met.
        let mut best: Option<(f32, u32, bool)> = None;
        self.1.walk(o, d, tmax, |i| {
            if let Some((t, facing)) = meet(&self.0[i as usize], o, d, tmax)
                && best.is_none_or(|(bt, bi, _)| t < bt || (t == bt && i < bi))
            {
                best = Some((t, i, facing));
            }
            best.map_or(f32::INFINITY, |b| b.0)
        });
        best.map(|(t, i, facing)| {
            let tri = &self.0[i as usize];
            Hit::new(t, ray_query::cell_behind(ray, t, self.2), tri.material).orientation(|| {
                let [a, b, c] = tri.corners;
                triangles::orientation32(cross(sub(b, a), sub(c, a)), facing)
            })
        })
    }
}

/// The same in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// tree's wide nodes, 28 words each (four boxes, four child words, as [`tree::Tree::node_words`]);
/// 2 the triangles' indices in the leaves' order.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.order: array<u32>;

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

fn $self.perm(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z + a.z * b.y, a.z * b.x + a.x * b.z, a.x * b.y + a.y * b.x);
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

// Where the ray meets triangle k within [0, tmax]: (t, 1 facing or -1 not), or t < 0: missed.
fn $self.meet(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32) -> vec2<f32> {
    let none = vec2<f32>(-1.0, 0.0);
    let a = $self.corner(k, 0u);
    let e1 = $self.corner(k, 1u) - a;
    let e2 = $self.corner(k, 2u) - a;
    let p = $self.cross(d, e2);
    let det = $self.dot(e1, p);
    let s = o - a;
    let u = $self.dot(s, p);
    let q = $self.cross(s, e1);
    let v = $self.dot(d, q);
    let x = vec3<f32>(u, v, det - u - v);
    let bound = $self.bounds(d, e1, e2, s);
    let pos = x > bound;
    let neg = x < -bound;
    if (any(pos) && any(neg)) { return none; }
    var sign = 0.0;
    if (all(pos)) {
        sign = 1.0;
    } else if (all(neg)) {
        sign = -1.0;
    } else {
        let sides = triangle_sides(o, d, a, $self.corner(k, 1u), $self.corner(k, 2u));
        if (all(sides >= vec3<i32>(0)) && any(sides > vec3<i32>(0))) {
            sign = 1.0;
        } else if (all(sides <= vec3<i32>(0)) && any(sides < vec3<i32>(0))) {
            sign = -1.0;
        } else {
            return none;
        }
    }
    if (det == 0.0) { return none; }
    let t = $self.dot(e2, q) * (1.0 / det);
    if (!(t >= 0.0 && t <= tmax)) { return none; }
    return vec2<f32>(t, sign);
}

// The distance at which the ray enters box `lo`, `hi` within [0, limit], or -1 (tree::enters).
fn $self.enters(lo: vec3<f32>, hi: vec3<f32>, o: vec3<f32>, d: vec3<f32>, limit: f32) -> f32 {
    var near = 0.0;
    var far = limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38;
    for (var a = 0u; a < 3u; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] > hi[a]) { return -1.0; }
            continue;
        }
        let t1 = (lo[a] - o[a]) / d[a];
        let t2 = (hi[a] - o[a]) / d[a];
        near = max(near, min(t1, t2));
        far = min(far, max(t1, t2));
    }
    if (near <= far) { return near; }
    return -1.0;
}

fn $self.child_box(w: u32, c: u32, hi: bool) -> vec3<f32> {
    let b = w + 6u * c + select(0u, 3u, hi);
    return vec3<f32>(bitcast<f32>($self.nodes[b]), bitcast<f32>($self.nodes[b + 1u]), bitcast<f32>($self.nodes[b + 2u]));
}

// The edge type's cell of a hit (ray_query::cell_behind): the point the knob `behind` past it.
fn $self.cell_behind(ray: Ray, t: f32) -> vec3<i32> {
    let d = ray.dir;
    let s = f32($knob.behind) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    return vec3<i32>(floor(ray.origin + d * t + d * s));
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    var limit = tmax;
    var stack: array<u32, 128>;
    var times: array<f32, 128>;
    stack[0] = 0u;
    times[0] = 0.0;
    var top = 1u;
    var root = true;
    while (top > 0u) {
        top -= 1u;
        let kid = stack[top];
        if (!root && times[top] > limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38) { continue; }
        if ((kid & 0x80000000u) != 0u) {
            let first = kid & 0x0FFFFFFFu;
            let count = (kid >> 28u) & 7u;
            for (var j = first; j < first + count; j++) {
                let k = $self.order[j];
                let m = $self.meet(k, o, d, tmax);
                if (m.x >= 0.0 && (best < 0 || m.x < bt || (m.x == bt && i32(k) < best))) {
                    best = i32(k);
                    bt = m.x;
                    facing = m.y > 0.0;
                    limit = min(limit, bt);
                }
            }
            continue;
        }
        root = false;
        let w = 28u * kid;
        var gt: array<f32, 4>;
        var gk: array<u32, 4>;
        var n = 0u;
        for (var c = 0u; c < 4u; c++) {
            let cw = $self.nodes[w + 24u + c];
            if (cw == 0xFFFFFFFFu) { continue; }
            let t = $self.enters($self.child_box(w, c, false), $self.child_box(w, c, true), o, d, limit);
            if (t < 0.0) { continue; }
            // Insertion keeping the nearest last.
            var j = n;
            while (j > 0u && gt[j - 1u] < t) {
                gt[j] = gt[j - 1u];
                gk[j] = gk[j - 1u];
                j -= 1u;
            }
            gt[j] = t;
            gk[j] = cw;
            n += 1u;
        }
        for (var j = 0u; j < n; j++) {
            stack[top] = gk[j];
            times[top] = gt[j];
            top += 1u;
        }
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
/// it was given last and the tree over them.
#[inline]
pub fn query(node: &Node) -> Mesh {
    Mesh(node.tris.clone(), node.tree.clone(), node.behind)
}

#[derive(Default)]
pub struct Node {
    tris: triangles::Value,
    tree: std::sync::Arc<tree::Tree>,
    /// How many times the triangles changed.
    version: u64,
    /// The parts its query's hits hold ([`ray_query::held_out`]).
    held: u32,
    /// How far past a hit the point naming its cell is taken.
    behind: f32,
}

impl Node {
    fn rebuild(&mut self) {
        let boxes: Vec<[[f32; 3]; 2]> = self
            .tris
            .iter()
            .map(|t| {
                let [a, b, c] = t.corners;
                [[0, 1, 2].map(|k| a[k].min(b[k]).min(c[k])), [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k]))]
            })
            .collect();
        self.tree = std::sync::Arc::new(tree::build(&boxes));
        self.version += 1;
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let tris: &triangles::Value = io.input(0);
            if **tris != *self.tris || self.version == 0 {
                self.tris = tris.clone();
                self.rebuild();
            }
        } else {
            ray_query::put(io, 0, self.held, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let mut tris = vec![];
        for t in self.tris.iter() {
            Triangle::write(t, &mut tris);
        }
        let mut order = self.tree.order.clone();
        // A binding is never empty.
        order.push(0);
        vec![tris, self.tree.node_words(), order]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.tris = words[0].as_chunks::<{ Triangle::WORDS }>().0.iter().map(|w| Triangle::read(w)).collect::<Vec<_>>().into();
        self.rebuild();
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
            "The nearest of a mesh's triangles along the ray, through a four-wide bounding volume hierarchy.",
            mr_core::node_maker(|k| Box::new(Node { held: ray_query::held_out(k, 0), behind: k.get("behind") as f32, ..Node::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ray_query::Full;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// Through the tree the query answers as trying every triangle in turn does, over random
    /// meshes on a coarse grid (shared edges, triangles listed twice, rays through corners and
    /// in planes) and random rays.
    #[test]
    fn the_wide_tree_answers_as_every_triangle_tried() {
        let mut s = 11u64;
        let mut met = 0;
        for round in 0..400 {
            let mut r = |m: u32| next(&mut s) % m;
            let point = |r: &mut dyn FnMut(u32) -> u32| [0, 1, 2].map(|_| r(17) as f32 * 0.5 - 4.0);
            let mut tris: Vec<Triangle> = (0..r(60) + 1).map(|_| Triangle { corners: [point(&mut r), point(&mut r), point(&mut r)], material: 1 + r(5) as u16 }).collect();
            for _ in 0..r(4) {
                let k = r(tris.len() as u32) as usize;
                tris.push(Triangle { material: 9, ..tris[k] });
            }
            let mut node = Node { behind: ray_query::BEHIND, ..Node::default() };
            node.tris = tris.clone().into();
            node.rebuild();
            let mesh = query(&node);
            for _ in 0..200 {
                let origin = point(&mut r).map(|x| x * 1.5);
                let mut dir = point(&mut r).map(|x| x - 0.25 * r(2) as f32);
                if r(4) == 0 {
                    dir[r(3) as usize] = 0.0;
                }
                if dir == [0.0; 3] {
                    continue;
                }
                let ray = Ray { origin, dir };
                let got: Option<Hit<Full>> = mesh.cast(&ray, 1000.0);
                let mut want: Option<(f32, usize, bool)> = None;
                for (i, tri) in tris.iter().enumerate() {
                    if let Some((t, facing)) = meet(tri, origin, dir, 1000.0)
                        && want.is_none_or(|(bt, ..)| t < bt)
                    {
                        want = Some((t, i, facing));
                    }
                }
                let want: Option<Hit<Full>> = want.map(|(t, i, facing)| {
                    let [a, b, c] = tris[i].corners;
                    Hit::new(t, ray_query::cell_behind(&ray, t, ray_query::BEHIND), tris[i].material)
                        .orientation(|| triangles::orientation32(cross(sub(b, a), sub(c, a)), facing))
                });
                met += want.is_some() as u32;
                assert_eq!(got, want, "round {round}, ray {ray:?}");
            }
        }
        assert!(met > 5000, "only {met} rays met");
    }

    /// A triangle listed twice: the hit is the first, at t = 1.
    #[test]
    fn a_triangle_listed_twice_is_hit_as_the_first() {
        let corners = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let mut node = Node { behind: ray_query::BEHIND, ..Node::default() };
        node.tris = vec![Triangle { corners, material: 1 }, Triangle { corners, material: 9 }].into();
        node.rebuild();
        let ray = Ray { origin: [0.5, 0.5, 1.0], dir: [0.0, 0.0, -1.0] };
        let hit: Hit<Full> = query(&node).cast(&ray, 100.0).unwrap();
        assert_eq!((hit.t, hit.material), (1.0, 1));
    }
}
