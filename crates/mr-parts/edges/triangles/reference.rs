//! What the references over triangles share: each triangle in turn met in `f64` ([`meet`]: its
//! plane met where the ray's distance to it along the plane's normal runs out, the point kept if
//! the ray passes on the inner side of all three edges, decided exactly, [`super::sides`]), and
//! the nearest kept with the corner cases decided by knobs ([`Rules`], [`nearest`]).
use super::Triangle;
use mr_core::{Case, Keeps, Mode, Ray};

/// A point on an edge or corner of a triangle: a corner case of the node types meeting triangles.
pub const EDGE: Case = Case {
    name: "edge",
    doc: "a point on an edge or corner: 0 closed (the triangle's), 1 open (not), 2 any",
    answers: &[Mode { value: 0.0, name: "closed" }, Mode { value: 1.0, name: "open" }],
    any: Some(Mode { value: 2.0, name: "any" }),
    made: &[],
};

/// The answers to [`EDGE`] of a raster of closed triangles: on a GPU, which rounds the camera's
/// ray otherwise, one through an edge may pass beside the triangle.
pub(crate) const CLOSED: [Keeps; 2] = [Keeps { case: "edge", mode: "closed", apis: &["scalar"] }, Keeps { case: "edge", mode: "any", apis: &["wgsl"] }];

/// Which of equally near triangles is hit: a corner case of the same types.
pub const OVERLAP: Case = Case {
    name: "overlap",
    doc: "of equally near triangles: 0 the first listed, 1 the last, 2 any",
    answers: &[Mode { value: 0.0, name: "first" }, Mode { value: 1.0, name: "last" }],
    any: Some(Mode { value: 2.0, name: "any" }),
    made: &[],
};

/// A ray in a triangle's plane, which meets it nowhere, as the edge type says: a corner case of the
/// same types.
pub const PLANE: Case = Case { name: "plane", doc: "a ray in a triangle's plane: 0 misses it", answers: &[Mode { value: 0.0, name: "miss" }], any: None, made: &[] };

/// A point or vector in `f64`.
pub type V = [f64; 3];

pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The two triangles of the rectangle on the side `normal` (one axis, plus or minus one) of
/// cells: from `cell`, `extent[0]` cells along the axis `b` after the normal's and `extent[1]`
/// along the one after, `c` (in the cycle x, y, z). With the corners p(u, v) at `u` and `v`
/// times the extents, the orders (p00, p10, p11) and (p00, p11, p01), the last two corners of
/// each swapped where the cross product (in `f64`) points against the normal.
pub fn rectangle(cell: [i32; 3], normal: [i8; 3], extent: [u32; 2], material: u16) -> [Triangle; 2] {
    let a = normal.iter().position(|&n| n != 0).expect("a normal");
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let at = |u: u32, v: u32| {
        let mut p = cell;
        p[a] += i32::from(normal[a] > 0);
        p[b] += (u * extent[0]) as i32;
        p[c] += (v * extent[1]) as i32;
        p.map(|x| x as f32)
    };
    [[(0, 0), (1, 0), (1, 1)], [(0, 0), (1, 1), (0, 1)]].map(|order| {
        let mut corners = order.map(|(u, v)| at(u, v));
        let [p, q, r] = corners.map(|p| p.map(f64::from));
        if cross(sub(q, p), sub(r, p))[a] * f64::from(normal[a]) < 0.0 {
            corners.swap(1, 2);
        }
        Triangle { corners, material, parts: super::none() }
    })
}

/// Where the ray meets `tri` within `[0, tmax]`, and whether from the side its normal points to:
/// its plane met there ([`plane`]), the point inside.
#[cfg(test)]
pub(crate) fn meet(tri: &Triangle, ray: &Ray, tmax: f64, closed: bool) -> Option<(f64, V, bool)> {
    let (t, n) = plane(tri, ray, tmax)?;
    Some((t, n, inside(tri, ray, closed)?))
}

/// Whether the ray passes inside `tri`, decided exactly ([`super::sides`]): if so, whether from
/// the side its normal points to.
fn inside(tri: &Triangle, ray: &Ray, closed: bool) -> Option<bool> {
    super::within(super::sides(ray.origin, ray.dir, tri.corners), closed).map(|sign| sign > 0)
}

/// Where the ray meets the plane of `tri` within `[0, tmax]`, and the triangle's normal: the
/// distance in `f64`, held to `tmax` as the hit gives it, an `f32` (so a ray asked up to a hit's
/// own `t` reaches it).
fn plane(tri: &Triangle, ray: &Ray, tmax: f64) -> Option<(f64, V)> {
    let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
    let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
    let n = cross(sub(b, a), sub(c, a));
    let towards = dot(n, d);
    if towards == 0.0 {
        return None;
    }
    let t = dot(n, sub(a, o)) / towards;
    (t >= 0.0 && f64::from(t as f32) <= tmax).then_some((t, n))
}

/// The way into a triangle of normal `n` from the side a ray met it on (`facing`: the side `n`
/// points to), as long as `n`: behind the triangle, for that ray.
pub fn into(n: V, facing: bool) -> V {
    if facing { n.map(|c| -c) } else { n }
}

/// Which of equally near triangles is hit.
#[derive(Clone, Copy)]
enum Overlap {
    First,
    Last,
    Any,
}

/// How corner cases are decided.
#[derive(Clone, Copy)]
pub struct Rules {
    /// Whether a triangle's edges are its own: one way, or both where free.
    closed: &'static [bool],
    overlap: Overlap,
    /// Whether a triangle the ray starts on (its `t`, as the hit gives it, 0) is met there: one
    /// way, or both where free.
    starts: &'static [bool],
    /// Which of the distinct answers allowed.
    rank: usize,
}

impl Rules {
    /// The rules of knobs `edge` and `overlap`, `rank` (the latter two named by the caller); a
    /// triangle the ray starts on is met.
    pub fn of(k: &mr_core::Knobs, overlap: &str, rank: &str) -> Rules {
        let closed: &[bool] = match k.get("edge") {
            0.0 => &[true],
            1.0 => &[false],
            _ => &[true, false],
        };
        let overlap = match k.get(overlap) {
            0.0 => Overlap::First,
            1.0 => Overlap::Last,
            _ => Overlap::Any,
        };
        Rules { closed, overlap, starts: &[true], rank: k.get(rank) as usize }
    }

    /// These, the triangle a ray starts on decided by the value `start` of a knob: 0 met, 1 missed,
    /// else either.
    pub fn starting(self, start: f64) -> Rules {
        let starts: &[bool] = match start {
            0.0 => &[true],
            1.0 => &[false],
            _ => &[true, false],
        };
        Rules { starts, ..self }
    }
}

/// The answer of rank `rules.rank` (the last where there are fewer) of the distinct answers the
/// `rules` allow along `ray` within `[0, tmax]` over the triangles `set` lists: per rule of the start and of
/// the edges, the equally nearest triangles, each made a hit by `hit` (t, the normal, whether met from the side
/// it points to, its index in `set`, the triangle), those the rule of overlaps keeps added to the answers by `allow`
/// (none: a miss).
pub fn nearest<H: Copy>(
    set: impl Iterator<Item = Triangle> + Clone,
    ray: &Ray,
    tmax: f64,
    rules: &Rules,
    hit: impl Fn(f64, V, bool, u32, &Triangle) -> H,
    allow: impl Fn(&mut Vec<Option<H>>, &[H]),
) -> Option<H> {
    let mut answers = vec![];
    let ways = rules.starts.iter().flat_map(|&start| rules.closed.iter().map(move |&closed| (start, closed)));
    for (start, closed) in ways {
        // The nearest, in the order listed.
        let mut near: Vec<(f64, V, bool, u32, Triangle)> = vec![];
        for (i, tri) in (0u32..).zip(set.clone()) {
            // Whether it is inside is asked last, of those no farther than the nearest so far: by
            // far the dearest of what must hold.
            if let Some((t, n)) = plane(&tri, ray, tmax)
                && (start || t as f32 != 0.0)
                && near.first().is_none_or(|&(b, ..)| t <= b)
                && let Some(facing) = inside(&tri, ray, closed)
            {
                near.retain(|&(b, ..)| t == b);
                near.push((t, n, facing, i, tri));
            }
        }
        let hits: Vec<H> = near.iter().map(|(t, n, f, i, tri)| hit(*t, *n, *f, *i, tri)).collect();
        match rules.overlap {
            Overlap::First => allow(&mut answers, &hits[..hits.len().min(1)]),
            Overlap::Last => allow(&mut answers, &hits[hits.len().saturating_sub(1)..]),
            Overlap::Any => allow(&mut answers, &hits),
        }
    }
    answers.get(rules.rank).or(answers.last()).copied().flatten()
}

/// The texture coordinate at the point `p` of the triangle with corners `corners` holding the
/// coordinates `at` (one per corner, in the same order), in `f64`: the corners' coordinates
/// weighted by `p`'s barycentric weights, each corner's weight the area of the triangle `p`
/// makes with the other two corners, signed along the triangle's normal, over the whole
/// triangle's area. At a corner its own coordinate; on an edge the two ends' alone. A triangle
/// of no area (normal 0) has no coordinate inside it: its first corner's is given.
#[cfg(test)]
pub(crate) fn interpolated(corners: [V; 3], at: [[f64; 2]; 3], p: V) -> [f64; 2] {
    let w = weights(corners, p);
    [0, 1].map(|i| w[0] * at[0][i] + w[1] * at[1][i] + w[2] * at[2][i])
}

/// How far u and v each go at most per unit of the world along the triangle of edges `e1` = b - a
/// and `e2` = c - a over which they go evenly, the coordinates of its corners `at`, in `f64`: with
/// the edges' products g11, g12 and g22 and a coordinate going up by d1 and d2 along them, the
/// root of `(d1^2 g22 - 2 d1 d2 g12 + d2^2 g11) / (g11 g22 - g12^2)`, its gradient's length;
/// zero of a triangle of no area.
pub fn stretch(e1: V, e2: V, at: [[f64; 2]; 3]) -> [f64; 2] {
    let (g11, g12, g22) = (dot(e1, e1), dot(e1, e2), dot(e2, e2));
    // The same as g11 g22 - g12^2, exactly 0 where the edges lie on one line.
    let n = cross(e1, e2);
    let det = dot(n, n);
    if det == 0.0 {
        return [0.0; 2];
    }
    [0, 1].map(|i| {
        let (d1, d2) = (at[1][i] - at[0][i], at[2][i] - at[0][i]);
        ((d1 * d1 * g22 - 2.0 * d1 * d2 * g12 + d2 * d2 * g11).max(0.0) / det).sqrt()
    })
}

/// The barycentric weights of the point `p` in the triangle with corners `corners`, in `f64`,
/// as [`interpolated`] weighs the corners: each corner's the area of the triangle `p` makes with
/// the other two, signed along the triangle's normal, over the whole triangle's area; a
/// triangle of no area weighs its first corner alone. A point off the plane weighs as its
/// projection onto it. The hit's part [`crate::edges::ray_query::Weights`] holds the second and
/// third.
pub fn weights(corners: [V; 3], p: V) -> [f64; 3] {
    let [a, b, c] = corners;
    let n = cross(sub(b, a), sub(c, a));
    let whole = dot(n, n);
    if whole == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    [(b, c), (c, a), (a, b)].map(|(x, y)| dot(n, cross(sub(x, p), sub(y, p))) / whole)
}

/// The hit's part [`crate::edges::ray_query::Weights`] on triangle `tri`, listed `i`th, met at
/// `t` along the ray from `o` along `d`: the [`weights`] of its second and third corner at the
/// point met, rounded, and its id `i + 1` (0 is no triangle).
pub(crate) fn weights_of<S>(tri: &Triangle<S>, i: u32, o: V, d: V, t: f64) -> ([f32; 2], u32) {
    let p = [0, 1, 2].map(|k| o[k] + d[k] * t);
    let w = weights(tri.corners.map(|c| c.map(f64::from)), p);
    ([w[1] as f32, w[2] as f32], i + 1)
}

#[cfg(test)]
mod tests {
    use super::interpolated;

    const CORNERS: [[f64; 3]; 3] = [[0.0, 0.0, 1.0], [4.0, 0.0, 1.0], [0.0, 2.0, 3.0]];
    const AT: [[f64; 2]; 3] = [[8.0, 16.0], [24.0, 16.0], [8.0, 0.0]];

    #[test]
    fn the_coordinate_at_a_corner_is_its_own_and_between_corners_their_weighted_mean() {
        for (c, at) in CORNERS.iter().zip(AT) {
            assert_eq!(interpolated(CORNERS, AT, *c), at);
        }
        assert_eq!(interpolated(CORNERS, AT, [2.0, 0.0, 1.0]), [16.0, 16.0]);
        assert_eq!(interpolated(CORNERS, AT, [1.0, 1.0, 2.0]), [12.0, 8.0]);
        let flat = [[0.0; 3], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]];
        assert_eq!(interpolated(flat, AT, [0.5; 3]), AT[0]);
    }

    /// The hit's weights in `f32` (`triangles::weights`, Möller and Trumbore's) against the
    /// definition in `f64` ([`super::weights`] of the point met): the same where the numbers are
    /// whole quarters, within a few rounding steps of `f32` on a slanted triangle met slanting.
    #[test]
    fn the_weights_of_a_hit_are_those_the_definition_gives_of_the_point_met() {
        use super::super::weights as weights32;
        let up = [0.0, 0.0, 1.0];
        let corners32 = CORNERS.map(|c| c.map(|x| x as f32));
        // Up through (1, 0.5): in the plane z = 1 + y (corner c at (0, 2, 3)), weights
        // [1 / 4, 1 / 4]: a + (b - a) / 4 + (c - a) / 4 = (1, 0.5, 1.5).
        let p = [1.0, 0.5, 1.5];
        let w = super::weights(CORNERS, p);
        assert_eq!(w, [0.5, 0.25, 0.25]);
        assert_eq!(weights32(corners32, [1.0, 0.5, 0.0], up), [0.25, 0.25]);
        // Each corner weighs itself alone.
        for (k, c) in CORNERS.iter().enumerate() {
            let w = super::weights(CORNERS, *c);
            assert_eq!(w, [0, 1, 2].map(|j| if j == k { 1.0 } else { 0.0 }));
        }
        let slanted = [[5.0, 0.0, 0.0], [5.0, 4.0, 1.0], [6.0, 0.0, 4.0]];
        for (o, d) in [([0.0, 1.0, 1.25], [1.0, 0.0, 0.0]), ([0.1, 0.3, 0.7], [1.0, 0.13, 0.21])] {
            let w32 = weights32(slanted, o, d);
            let (o64, d64) = (o.map(f64::from), d.map(f64::from));
            let s64 = slanted.map(|c| c.map(f64::from));
            let n = super::cross(super::sub(s64[1], s64[0]), super::sub(s64[2], s64[0]));
            let t = super::dot(n, super::sub(s64[0], o64)) / super::dot(n, d64);
            let w = super::weights(s64, [0, 1, 2].map(|k| o64[k] + d64[k] * t));
            for k in 0..2 {
                assert!((f64::from(w32[k]) - w[k + 1]).abs() < 1e-6, "{o:?} {d:?}: {w32:?} against {w:?}");
            }
        }
        // A ray in the plane: none.
        assert_eq!(weights32(corners32, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), [0.0, 0.0]);
    }

    /// The place in the map from a hit's weights (`triangles::mapped`) against the definition
    /// ([`interpolated`] of the point met): the same at the corners, an edge's middle and the
    /// point weighing a quarter each of b and c, whose numbers are whole quarters.
    #[test]
    fn the_place_in_the_map_from_the_weights_is_the_interpolated_coordinate() {
        let at32 = AT.map(|c| c.map(|x| x as f32));
        let points = [([0.0, 0.0], [0.0, 0.0, 1.0]), ([1.0, 0.0], [4.0, 0.0, 1.0]), ([0.0, 1.0], [0.0, 2.0, 3.0]),
            ([0.5, 0.0], [2.0, 0.0, 1.0]), ([0.25, 0.25], [1.0, 0.5, 1.5])];
        for (w, p) in points {
            let want = interpolated(CORNERS, AT, p).map(|x| x as f32);
            assert_eq!(super::super::mapped(at32, w), want, "{w:?}");
        }
    }
}
