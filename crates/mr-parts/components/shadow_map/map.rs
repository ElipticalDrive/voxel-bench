//! A light's shadow map: how far a ray from the light goes, per texel, until it meets the
//! world, and the share of the light a point sees by it.
//!
//! A direction light's is one square sheet across its direction, fitted to the points it is
//! read at; a point's (and an area's, taken at its centre) the six faces of a cube around it. A
//! point's depth is its distance from where the texels' rays start; a texel lights it where that
//! depth, less `bias` sides of a texel there for each texel the filter reaches (its own, and `r`
//! to each side), is at most what its ray met: the wider the filter, the farther a slanted
//! surface's own depth strays within it.
use crate::edges::{
    ray_query::{RayQuery, Set},
    the_world::lighting::lights::{self, Kind, Light},
};
use mr_core::Ray;

/// The least side of a texel of a direction light's map (points all in one place).
const LEAST: f32 = 1.0 / 1024.0;

/// The node's knobs, as its component declares them.
#[derive(Clone, Copy)]
pub struct Knobs {
    pub size: i32,
    pub filter: i32,
    pub bias: f32,
    pub search: i32,
}

/// Where a map's texels lie, and what of the world it was cast for.
enum Laid {
    /// Across the direction `d` toward the light: texel (i, j) at `low` + (i, j) `side` along
    /// `u` and `v`, on the plane d . x = `top`; cast for the points whose places along `u`, `v` and
    /// `d` lie within `fitted`.
    Sheet { d: [f32; 3], u: [f32; 3], v: [f32; 3], top: f32, low: [f32; 2], side: f32, fitted: [[f32; 2]; 3] },
    /// On the faces of the cube around `at`, each from -1 to 1 along the two axes after its own; cast
    /// for the points towards the faces `shown`.
    Cube { at: [f32; 3], shown: [bool; 6] },
}

/// Where a point lies in a map.
struct Place {
    face: usize,
    texel: [i32; 2],
    depth: f32,
    /// The side of a texel at that depth.
    side: f32,
}

/// One light's map.
pub struct Map {
    laid: Laid,
    size: i32,
    /// The light's radius: the tangent of a direction light's angular one, half an area's
    /// diagonal; 0 for a light of no extent or not seen across it.
    radius: f32,
    /// Per texel, face by face and row by row: how far its ray went, `f32::MAX` where it met
    /// nothing.
    met: Vec<f32>,
    /// The least of `met`.
    nearest: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// The first of the axes where `|a|` comes first by `before`.
fn axis(a: [f32; 3], before: impl Fn(f32, f32) -> bool) -> usize {
    (1..3).fold(0, |best, k| if before(a[k].abs(), a[best].abs()) { k } else { best })
}

/// Two unit vectors across unit `d` and each other: unit(d x e), e the axis of d's smallest
/// component, and d x it.
fn across(d: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let cross = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|k| a[(k + 1) % 3] * b[(k + 2) % 3] - a[(k + 2) % 3] * b[(k + 1) % 3]);
    let mut e = [0.0; 3];
    e[axis(d, |a, b| a < b)] = 1.0;
    let u = lights::unit(cross(d, e));
    (u, cross(d, u))
}

/// The radius of `light` ([`Map::radius`]).
fn radius(light: &Light) -> f32 {
    match light.kind {
        // Its extent is the same from every point.
        Kind::Direction => length(lights::extent(light, [0.0; 3]).0),
        _ => {
            let corner = |s: f32| length([0, 1, 2].map(|k| light.u[k] + s * light.v[k]));
            corner(1.0).max(corner(-1.0))
        }
    }
}

/// The lowest and highest of `values`.
fn bounds(values: impl Iterator<Item = f32>) -> [f32; 2] {
    values.fold([f32::MAX, f32::MIN], |[a, b], v| [a.min(v), b.max(v)])
}

/// The face of a cube around the origin that `w` points to, and where on it, from -1 to 1.
fn on_cube(w: [f32; 3]) -> (usize, [f32; 2]) {
    let a = axis(w, |a, b| a > b);
    let far = w[a].abs();
    (2 * a + usize::from(w[a] < 0.0), [w[(a + 1) % 3] / far, w[(a + 2) % 3] / far])
}

impl Map {
    /// The map of `light` for `points`, seen across its extent where `extent`, its rays from as
    /// `far` before the nearest point as the light reaches (a light with a place: from
    /// there to whatever stands farthest, a point being asked at any distance from it).
    pub fn cast<I: Set, Q: RayQuery<I> + ?Sized>(light: &Light, extent: bool, far: f32, points: &[[f32; 3]], query: &Q, k: &Knobs) -> Map {
        let radius = if extent { radius(light) } else { 0.0 };
        let n = k.size;
        let met = |origin, dir, tmax| query.cast(&Ray { origin, dir }, tmax).map_or(f32::MAX, |h| h.t);
        let texels = || (0..n).flat_map(|j| (0..n).map(move |i| [i as f32 + 0.5, j as f32 + 0.5]));
        let (laid, met) = match light.kind {
            // No point: cast for none.
            _ if points.is_empty() => (Laid::Cube { at: light.at, shown: [false; 6] }, vec![]),
            Kind::Direction => {
                let d = light.at;
                let (u, v) = across(d);
                let along = |a: [f32; 3]| bounds(points.iter().map(|&p| dot(a, p)));
                let ([u0, u1], [v0, v1], [d0, d1]) = (along(u), along(v), along(d));
                // The texels read beyond the points' own stay on the sheet.
                let pad = 1 + if radius > 0.0 { k.search } else { k.filter };
                let side = ((u1 - u0).max(v1 - v0) / (n - 2 * pad).max(1) as f32).max(LEAST);
                let low = [u0, v0].map(|c| c - pad as f32 * side);
                let top = d1 + far;
                let from = |[x, y]: [f32; 2]| {
                    let (a, b) = (low[0] + x * side, low[1] + y * side);
                    [0, 1, 2].map(|k| u[k] * a + v[k] * b + d[k] * top)
                };
                let sheet = texels().map(|t| met(from(t), d.map(|c| -c), top - d0 + 1.0)).collect();
                (Laid::Sheet { d, u, v, top, low, side, fitted: [[u0, u1], [v0, v1], [d0, d1]] }, sheet)
            }
            Kind::Point | Kind::Area => {
                let at = light.at;
                let mut shown = [false; 6];
                points.iter().for_each(|p| shown[on_cube([0, 1, 2].map(|k| p[k] - at[k])).0] = true);
                let faces = (0..6).flat_map(|face| {
                    let shown = shown[face];
                    texels().map(move |t| {
                        // No point of the frame lies towards this face: nothing reads it.
                        if !shown {
                            return f32::MAX;
                        }
                        let a = face / 2;
                        let mut w = [0.0; 3];
                        w[a] = if face % 2 == 1 { -1.0 } else { 1.0 };
                        (0..2).for_each(|k| w[(a + 1 + k) % 3] = t[k] * 2.0 / n as f32 - 1.0);
                        met(at, lights::unit(w), f32::MAX)
                    })
                });
                (Laid::Cube { at, shown }, faces.collect())
            }
        };
        let nearest = met.iter().copied().fold(f32::MAX, f32::min);
        Map { laid, size: n, radius, met, nearest }
    }

    /// Where `p` lies.
    fn place(&self, p: [f32; 3]) -> Place {
        let n = self.size as f32;
        let texel = |at: [f32; 2]| at.map(|c| (c.floor() as i32).clamp(0, self.size - 1));
        match self.laid {
            Laid::Sheet { d, u, v, top, low, side, .. } => {
                let at = [(dot(u, p) - low[0]) / side, (dot(v, p) - low[1]) / side];
                Place { face: 0, texel: texel(at), depth: top - dot(d, p), side }
            }
            Laid::Cube { at, .. } => {
                let w = [0, 1, 2].map(|k| p[k] - at[k]);
                let (face, on) = on_cube(w);
                let depth = length(w);
                Place { face, texel: texel(on.map(|c| (c + 1.0) * 0.5 * n)), depth, side: 2.0 * depth / n }
            }
        }
    }

    /// What texel `[i, j]` of `face` met.
    fn at(&self, face: usize, [i, j]: [i32; 2]) -> f32 {
        let n = self.size as usize;
        self.met[(face * n + j as usize) * n + i as usize]
    }

    /// Whether the map was cast for `p` too: a direction light's sheet spans the box of the points
    /// it was cast for (what lies past its edge or behind them it never met), a cube has the faces
    /// they lie towards.
    fn covers(&self, p: [f32; 3]) -> bool {
        match self.laid {
            Laid::Sheet { d, u, v, fitted, .. } => [u, v, d].iter().zip(fitted).all(|(&a, [low, high])| (low..=high).contains(&dot(a, p))),
            Laid::Cube { at, shown } => shown[on_cube([0, 1, 2].map(|k| p[k] - at[k])).0],
        }
    }

    /// The share of the light `p` sees; none of a point the map was not cast for.
    pub fn share(&self, p: [f32; 3], k: &Knobs) -> Option<f32> {
        self.covers(p).then(|| self.seen(p, k))
    }

    /// The share of the light `p`, a point the map was cast for, sees.
    fn seen(&self, p: [f32; 3], k: &Knobs) -> f32 {
        let at = self.place(p);
        // What a texel must have met at least to light the point, by a filter of `r`.
        let least = |r: i32| at.depth - k.bias * at.side * (r + 1) as f32;
        if self.radius == 0.0 {
            return self.lit(&at, least(k.filter), k.filter);
        }
        // The filter's width is not known before the search: it tests as the narrowest.
        let Some(blocker) = self.blocker(&at, least(0), k.search) else { return 1.0 };
        let penumbra = self.spread(at.depth - blocker, blocker);
        let r = ((penumbra / at.side).round() as i32).clamp(0, k.search);
        self.lit(&at, least(r), r)
    }

    /// How far a shadow's edge spreads to each side `behind` a blocker at depth `blocker`.
    fn spread(&self, behind: f32, blocker: f32) -> f32 {
        match self.laid {
            Laid::Sheet { .. } => self.radius * behind,
            Laid::Cube { .. } => self.radius * behind / blocker,
        }
    }

    /// The share of the texels up to `r` from the point's (at the map's edge, those there again)
    /// that met nothing before `least`.
    fn lit(&self, at: &Place, least: f32, r: i32) -> f32 {
        let near = |c: i32| (c - r..=c + r).map(|x| x.clamp(0, self.size - 1));
        let lit = near(at.texel[1]).flat_map(|j| near(at.texel[0]).map(move |i| [i, j])).filter(|&t| least <= self.at(at.face, t)).count();
        lit as f32 / ((2 * r + 1) * (2 * r + 1)) as f32
    }

    /// The mean depth of what the texels near the point's met before `least`, if any did: near
    /// is as far as the nearest thing the map met could spread a shadow, at most `search`; for a
    /// cube always `search`.
    fn blocker(&self, at: &Place, least: f32, search: i32) -> Option<f32> {
        let r = match self.laid {
            Laid::Sheet { .. } => ((self.spread(at.depth - self.nearest, self.nearest) / at.side).ceil() as i32).clamp(0, search),
            Laid::Cube { .. } => search,
        };
        let near = |c: i32| (c - r).max(0)..=(c + r).min(self.size - 1);
        let (mut sum, mut count) = (0.0f64, 0u32);
        for j in near(at.texel[1]) {
            for m in near(at.texel[0]).map(|i| self.at(at.face, [i, j])).filter(|&m| m < least) {
                sum += f64::from(m);
                count += 1;
            }
        }
        (count > 0).then(|| (sum / f64::from(count)) as f32)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
