//! What the references over triangles share: each triangle in turn met in `f64` ([`meet`]: its
//! plane met where the ray's distance to it along the plane's normal runs out, the point kept if
//! the ray passes on the inner side of all three edges, decided exactly, [`super::sides`]), and
//! the nearest kept with the corner cases decided by knobs ([`Rules`], [`nearest`]).
use super::{Triangle, Value};
use mr_core::Ray;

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

/// Where the ray meets `tri` within `[0, tmax]`, and whether from the side its normal points to:
/// inside decided exactly ([`super::sides`]), the distance in `f64`.
pub fn meet(tri: &Triangle, ray: &Ray, tmax: f64, closed: bool) -> Option<(f64, V, bool)> {
    let sign = super::within(super::sides(ray.origin, ray.dir, tri.corners), closed)?;
    let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
    let [a, b, c] = tri.corners.map(|p| p.map(f64::from));
    let n = cross(sub(b, a), sub(c, a));
    let towards = dot(n, d);
    if towards == 0.0 {
        return None;
    }
    let t = dot(n, sub(a, o)) / towards;
    (0.0..=tmax).contains(&t).then_some((t, n, sign > 0))
}

/// Which of equally near triangles is hit.
#[derive(Clone, Copy)]
pub enum Overlap {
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
    /// Which of the distinct answers allowed.
    rank: usize,
}

impl Rules {
    /// The rules of knobs `edge` and `overlap`, `rank` (the latter two named by the caller).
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
        Rules { closed, overlap, rank: k.get(rank) as usize }
    }
}

/// The answer of rank `rules.rank` (the last where there are fewer) of the distinct answers the
/// `rules` allow along `ray` within `[0, tmax]` over triangles `set`: per rule of the edges, the
/// equally nearest triangles, each made a hit by `hit` (t, the normal, whether met from the side
/// it points to, the material), those the rule of overlaps keeps added to the answers by `allow`
/// (none: a miss).
pub fn nearest<H: Copy>(
    set: &Value,
    ray: &Ray,
    tmax: f64,
    rules: &Rules,
    hit: impl Fn(f64, V, bool, u16) -> H,
    allow: impl Fn(&mut Vec<Option<H>>, &[H]),
) -> Option<H> {
    let mut answers = vec![];
    for &closed in rules.closed {
        // The nearest, in the order listed.
        let mut near: Vec<(f64, V, bool, u16)> = vec![];
        for tri in set.iter() {
            if let Some((t, n, facing)) = meet(tri, ray, tmax, closed)
                && near.first().is_none_or(|&(b, ..)| t <= b)
            {
                near.retain(|&(b, ..)| t == b);
                near.push((t, n, facing, tri.material));
            }
        }
        let hits: Vec<H> = near.into_iter().map(|(t, n, f, m)| hit(t, n, f, m)).collect();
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
pub fn interpolated(corners: [V; 3], at: [[f64; 2]; 3], p: V) -> [f64; 2] {
    let [a, b, c] = corners;
    let n = cross(sub(b, a), sub(c, a));
    let whole = dot(n, n);
    if whole == 0.0 {
        return at[0];
    }
    let w = [(b, c), (c, a), (a, b)].map(|(x, y)| dot(n, cross(sub(x, p), sub(y, p))) / whole);
    [0, 1].map(|i| w[0] * at[0][i] + w[1] * at[1][i] + w[2] * at[2][i])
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
}
