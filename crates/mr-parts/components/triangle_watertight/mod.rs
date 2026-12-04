//! Rays against every triangle of a mesh, brute force, by the watertight intersection of Woop,
//! Benthin and Wald (JCGT 2013): the ray's frame sheared so it runs along +z, the edge functions
//! of the projected corners deciding inside (edges included); where one is within its rounding of
//! 0, decided exactly by [`triangles::sides`] (not by the paper's `f64` recomputation). The
//! nearest kept by the computed t, of equal ones the first listed. Its t is computed otherwise
//! than Möller and Trumbore's, so it differs from the brute force of `triangle_query` by
//! rounding (not lossy), never in which triangles are met. A hit names the cell just behind its
//! point along the ray (how far, the knob `behind`), and where asked the triangle's orientation
//! as the edge type of triangles states it. The triangles are kept as the node's state, given to
//! the device as words.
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
/// Where the ray from `o` along `d` meets `tri` within `[0, tmax]` by the watertight
/// intersection: t, and whether from the side its normal points to.
fn meet(tri: &Triangle, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
    // The axis of the largest |d| (the first of equal ones) goes to z, the others keep their
    // cyclic order (swapped where d runs towards -z).
    let mut kz = 0;
    for a in 1..3 {
        if d[a].abs() > d[kz].abs() {
            kz = a;
        }
    }
    if !(d[kz] != 0.0 && d[kz].is_finite()) {
        return None;
    }
    let (mut kx, mut ky) = ((kz + 1) % 3, (kz + 2) % 3);
    if d[kz] < 0.0 {
        std::mem::swap(&mut kx, &mut ky);
    }
    let (sx, sy, sz) = (d[kx] / d[kz], d[ky] / d[kz], 1.0 / d[kz]);
    // Each corner sheared: x, y, and z; with the sums of the sizes of the terms (the rounding).
    let shear = |c: [f32; 3]| {
        let p = sub(c, o);
        let (x, y) = (p[kx] - sx * p[kz], p[ky] - sy * p[kz]);
        let (mx, my) = (p[kx].abs() + (sx * p[kz]).abs(), p[ky].abs() + (sy * p[kz]).abs());
        ([x, y, p[kz]], [mx, my])
    };
    let [(a, ma), (b, mb), (c, mc)] = tri.corners.map(shear);
    let x = [c[0] * b[1] - c[1] * b[0], a[0] * c[1] - a[1] * c[0], b[0] * a[1] - b[1] * a[0]];
    let k = |m: f32| m * (1.0 / 524288.0) + f32::from_bits(7 << 23);
    let bound = [
        k(mc[0] * mb[1] + mc[1] * mb[0]),
        k(ma[0] * mc[1] + ma[1] * mc[0]),
        k(mb[0] * ma[1] + mb[1] * ma[0]),
    ];
    let sign = match clear(x, bound) {
        Clear::Out => return None,
        Clear::In(sign) => sign,
        Clear::Unsure => triangles::within(triangles::sides(o, d, tri.corners), true)?,
    };
    let det = x[0] + x[1] + x[2];
    if det == 0.0 {
        return None;
    }
    let terms = [x[0] * sz * a[2], x[1] * sz * b[2], x[2] * sz * c[2]];
    // A numerator within its rounding of 0 is 0 (a ray starting in the triangle's plane).
    let mut num = terms[0] + terms[1] + terms[2];
    if num.abs() <= k(terms[0].abs() + terms[1].abs() + terms[2].abs()) {
        num = 0.0;
    }
    let t = num / det;
    (t >= 0.0 && t <= tmax).then_some((t, sign > 0))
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
        // The nearest so far: t, the triangle, the side met.
        let mut best: Option<(f32, &Triangle, bool)> = None;
        for tri in self.0.iter() {
            if let Some((t, facing)) = meet(tri, o, d, tmax)
                && best.is_none_or(|(b, ..)| t < b)
            {
                best = Some((t, tri, facing));
            }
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

// Where the ray meets triangle k within [0, tmax]: (t, 1 facing or -1 not), or t < 0: missed.
fn $self.meet(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32) -> vec2<f32> {
    let none = vec2<f32>(-1.0, 0.0);
    var kz = 0u;
    if (abs(d.y) > abs(d[kz])) { kz = 1u; }
    if (abs(d.z) > abs(d[kz])) { kz = 2u; }
    if (d[kz] == 0.0) { return none; }
    var kx = (kz + 1u) % 3u;
    var ky = (kz + 2u) % 3u;
    if (d[kz] < 0.0) {
        let swap = kx;
        kx = ky;
        ky = swap;
    }
    let sx = d[kx] / d[kz];
    let sy = d[ky] / d[kz];
    let sz = 1.0 / d[kz];
    let pa = $self.corner(k, 0u) - o;
    let pb = $self.corner(k, 1u) - o;
    let pc = $self.corner(k, 2u) - o;
    let a = vec3<f32>(pa[kx] - sx * pa[kz], pa[ky] - sy * pa[kz], pa[kz]);
    let b = vec3<f32>(pb[kx] - sx * pb[kz], pb[ky] - sy * pb[kz], pb[kz]);
    let c = vec3<f32>(pc[kx] - sx * pc[kz], pc[ky] - sy * pc[kz], pc[kz]);
    let ma = vec2<f32>(abs(pa[kx]) + abs(sx * pa[kz]), abs(pa[ky]) + abs(sy * pa[kz]));
    let mb = vec2<f32>(abs(pb[kx]) + abs(sx * pb[kz]), abs(pb[ky]) + abs(sy * pb[kz]));
    let mc = vec2<f32>(abs(pc[kx]) + abs(sx * pc[kz]), abs(pc[ky]) + abs(sy * pc[kz]));
    let x = vec3<f32>(c.x * b.y - c.y * b.x, a.x * c.y - a.y * c.x, b.x * a.y - b.y * a.x);
    let tiny = bitcast<f32>(7u << 23u);
    let bound = vec3<f32>(
        (mc.x * mb.y + mc.y * mb.x) * (1.0 / 524288.0) + tiny,
        (ma.x * mc.y + ma.y * mc.x) * (1.0 / 524288.0) + tiny,
        (mb.x * ma.y + mb.y * ma.x) * (1.0 / 524288.0) + tiny);
    let pos = x > bound;
    let neg = x < -bound;
    if (any(pos) && any(neg)) { return none; }
    var sign = 0.0;
    if (all(pos)) {
        sign = 1.0;
    } else if (all(neg)) {
        sign = -1.0;
    } else {
        let sides = triangle_sides(o, d, $self.corner(k, 0u), $self.corner(k, 1u), $self.corner(k, 2u));
        if (all(sides >= vec3<i32>(0)) && any(sides > vec3<i32>(0))) {
            sign = 1.0;
        } else if (all(sides <= vec3<i32>(0)) && any(sides < vec3<i32>(0))) {
            sign = -1.0;
        } else {
            return none;
        }
    }
    let det = x.x + x.y + x.z;
    if (det == 0.0) { return none; }
    let terms = vec3<f32>(x.x * sz * a.z, x.y * sz * b.z, x.z * sz * c.z);
    var num = terms.x + terms.y + terms.z;
    if (abs(num) <= (abs(terms.x) + abs(terms.y) + abs(terms.z)) * (1.0 / 524288.0) + tiny) { num = 0.0; }
    let t = num / det;
    if (!(t >= 0.0 && t <= tmax)) { return none; }
    return vec2<f32>(t, sign);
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
        let m = $self.meet(k, o, d, tmax);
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
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let tris: &triangles::Value = io.input(0);
            if **tris != *self.tris {
                self.keep(tris);
                self.tris = tris.clone();
                self.version += 1;
            }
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

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// The rounding Möller and Trumbore's `u`, `v` and `det - u - v` may carry (as triangle_query).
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

    /// triangle_query's Möller-Trumbore meeting, the reference of the edges' decisions.
    fn meet_mt(tri: &Triangle, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
        let [a, b, c] = tri.corners;
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(d, e2);
        let det = dot(e1, p);
        let s = sub(o, a);
        let u = dot(s, p);
        let q = cross(s, e1);
        let v = dot(d, q);
        let sign = match clear([u, v, det - u - v], bounds(d, e1, e2, s)) {
            Clear::Out => return None,
            Clear::In(sign) => sign,
            Clear::Unsure => triangles::within(triangles::sides(o, d, tri.corners), true)?,
        };
        if det == 0.0 {
            return None;
        }
        let t = dot(e2, q) * (1.0 / det);
        (t >= 0.0 && t <= tmax).then_some((t, sign > 0))
    }

    /// Over made triangles and rays (corners on a grid of halves, so edges, corners and planes
    /// are met), hit or not and the side agree bit for bit with Möller and Trumbore's, t within
    /// 2 ulps.
    #[test]
    fn it_meets_as_moller_trumbore_does() {
        let mut s = 21u64;
        let (mut met, mut edge) = (0, 0);
        for _ in 0..20000 {
            let mut r = |m: u32| next(&mut s) % m;
            let point = |r: &mut dyn FnMut(u32) -> u32| [0, 1, 2].map(|_| r(9) as f32 * 0.5 - 2.0);
            let tri = Triangle { corners: [point(&mut r), point(&mut r), point(&mut r)], material: 1 };
            let o = point(&mut r).map(|x| x * 1.25);
            let mut d = [0, 1, 2].map(|_| r(11) as f32 * 0.5 - 2.5);
            if r(3) == 0 {
                d = sub(point(&mut r), o);
            }
            if d == [0.0; 3] {
                continue;
            }
            let (got, want) = (meet(&tri, o, d, 1000.0), meet_mt(&tri, o, d, 1000.0));
            assert_eq!(got.is_some(), want.is_some(), "{tri:?} {o:?} {d:?}: {got:?} {want:?}");
            if let (Some((t, f)), Some((u, g))) = (got, want) {
                assert_eq!(f, g, "{tri:?} {o:?} {d:?}");
                let ulps = (t.to_bits() as i64 - u.to_bits() as i64).abs();
                assert!(ulps <= 2 || (t - u).abs() <= 1e-6 * u.abs(), "{tri:?} {o:?} {d:?}: {t} {u}");
                met += 1;
                edge += (t == u) as u32;
            }
        }
        assert!(met > 1000, "only {met} rays met ({edge} equal)");
    }

    /// On the edge x + y = 2 the ray from (1, 1, 1) along -z hits (edges closed), at t = 1.
    #[test]
    fn a_ray_on_an_edge_hits() {
        let tri = Triangle { corners: [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], material: 1 };
        assert_eq!(meet(&tri, [1.0, 1.0, 1.0], [0.0, 0.0, -1.0], 100.0), Some((1.0, true)));
    }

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
                if *value != *node.tris {
                    node.keep(&value);
                    node.tris = value;
                }
                let mut fresh = vec![];
                tris.iter().for_each(|t| Triangle::write(t, &mut fresh));
                assert_eq!(node.words, fresh, "round {round}");
                let differing = (0..tris.len()).filter(|&k| old.get(k) != Some(&tris[k])).count();
                assert_eq!(node.touched - before, (differing * Triangle::WORDS) as u64, "round {round}");
            }
        }
    }
}
