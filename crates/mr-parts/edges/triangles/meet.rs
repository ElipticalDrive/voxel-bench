//! Where a ray meets a triangle, written once for the techniques over triangles to draw on, in
//! Rust ([`meet`]) and in WGSL (`triangle_meet`, declared with the type), in two parts for
//! callers meeting one triangle with many rays: [`prepare`] once, [`meet_prepared`] per ray: Möller and Trumbore's
//! barycentric coordinates, edges included, decided before any division; where one is within
//! its rounding of an edge, decided exactly by [`super::sides`].
use super::Triangle;

pub fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A triangle's geometric normal (corners b - a cross c - a), as computed in `f32`.
pub(crate) fn normal(tri: &Triangle) -> [f32; 3] {
    let [a, b, c] = tri.corners;
    cross(sub(b, a), sub(c, a))
}

/// The rounding Möller and Trumbore's `u`, `v` and `det - u - v` computed in `f32` may carry at
/// most, from the edges `e1`, `e2` and `s` (`o - a`) as computed: each a sum of products of three
/// numbers each rounded at most a few times (16 rounding steps of `f32` over the sum of the
/// products' sizes: twice what the operations can give), and 2^-120 more for the rounding of
/// numbers too small for `f32`'s normal range.
pub fn bounds(d: [f32; 3], e1: [f32; 3], e2: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let abs = |v: [f32; 3]| v.map(f32::abs);
    let perm = |a: [f32; 3], b: [f32; 3]| {
        [a[1] * b[2] + a[2] * b[1], a[2] * b[0] + a[0] * b[2], a[0] * b[1] + a[1] * b[0]]
    };
    let (p, q) = (perm(abs(d), abs(e2)), perm(abs(s), abs(e1)));
    let (u, v, det) = (dot(abs(s), p), dot(abs(d), q), dot(abs(e1), p));
    let k = |m: f32| m * (16.0 * f32::EPSILON / 2.0) + f32::from_bits(7 << 23);
    [k(u), k(v), k(det + u + v)]
}

/// What meeting a triangle takes of the triangle alone, computed once for any number of rays
/// ([`prepare`]; WGSL `triangle_prepare(a, b, c) -> TrianglePrepared`): its corners and its edges
/// from the first corner, `e1` = b - a and `e2` = c - a.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Prepared {
    pub corners: [[f32; 3]; 3],
    pub e1: [f32; 3],
    pub e2: [f32; 3],
}

/// The part of [`meet`] that depends on `tri` alone.
pub(crate) fn prepare(tri: &Triangle) -> Prepared {
    let [a, b, c] = tri.corners;
    Prepared { corners: tri.corners, e1: sub(b, a), e2: sub(c, a) }
}

/// Where the ray from `o` along `d` meets `tri` within `[0, tmax]`: the computed t, and whether
/// from the side its normal points to. Inside by the signs of `u`, `v` and `det - u - v` where
/// each is clear of its rounding ([`bounds`]), else decided exactly; a ray in the plane misses.
/// [`prepare`] and then [`meet_prepared`], for one ray.
pub(crate) fn meet(tri: &Triangle, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
    meet_prepared(&prepare(tri), o, d, tmax)
}

/// [`meet`] of the triangle `tri` was prepared from, per ray (WGSL
/// `triangle_meet_prepared(tri, o, d, tmax) -> vec2<f32>`).
pub(crate) fn meet_prepared(tri: &Prepared, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
    let (e1, e2) = (tri.e1, tri.e2);
    let p = cross(d, e2);
    let det = dot(e1, p);
    let s = sub(o, tri.corners[0]);
    let u = dot(s, p);
    let q = cross(s, e1);
    let v = dot(d, q);
    let (x, bound) = ([u, v, det - u - v], bounds(d, e1, e2, s));
    let (pos, neg) = (|k: usize| x[k] > bound[k], |k: usize| x[k] < -bound[k]);
    let sign = match ((0..3).any(pos), (0..3).any(neg)) {
        (true, true) => return None,
        _ if (0..3).all(pos) => 1,
        _ if (0..3).all(neg) => -1,
        _ => super::within(super::sides(o, d, tri.corners), true)?,
    };
    if det == 0.0 {
        return None;
    }
    let t = dot(e2, q) * (1.0 / det);
    (t >= 0.0 && t <= tmax).then_some((t, sign > 0))
}
