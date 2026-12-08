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
