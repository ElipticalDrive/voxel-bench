//! A ray held without rounding ([`Through`]), which tells on which side of a line of the cell grid
//! it passes, and whether it meets an edge of cells exactly; and vectors in `f64` ([`sub`], [`dot`],
//! [`cross`]).
use crate::mean::grow;
use mr_core::Ray;

/// A vector in `f64`.
pub type V = [f64; 3];

pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A ray without rounding: its origin, and its direction (of any length), each coordinate a sum of
/// f64 values, exactly (an expansion, [`grow`]).
pub struct Through {
    origin: [f32; 3],
    dir: [Vec<f64>; 3],
    /// The direction rounded to f64.
    near: [f64; 3],
    /// How far it goes along the second axis while it goes 1 along the first, rounded.
    slopes: [[f64; 3]; 3],
}

/// The most planes along an axis looked at for edges: farther out f32 tells no eighth of a cell.
const FARTHEST: f64 = 1048576.0;

/// `a b` as two values whose sum it is, exactly.
fn product(a: f64, b: f64) -> [f64; 2] {
    let p = a * b;
    [p, a.mul_add(b, -p)]
}

impl Through {
    fn new(origin: [f32; 3], dir: [Vec<f64>; 3]) -> Through {
        let near: [f64; 3] = [0, 1, 2].map(|k| dir[k].iter().sum());
        let slopes = near.map(|a| near.map(|b| b / a));
        Through { origin, dir, near, slopes }
    }

    /// The ray from `origin` along the sum of `terms`, each a vector times two numbers, whose
    /// products of the vector's coordinates with the first are exact in f64.
    pub(crate) fn along(origin: [f32; 3], terms: &[([f32; 3], f64, f64)]) -> Through {
        let dir = [0, 1, 2].map(|k| {
            let mut sum = vec![];
            for &(v, by, times) in terms {
                product(f64::from(v[k]) * by, times).into_iter().for_each(|x| grow(&mut sum, x));
            }
            sum
        });
        Through::new(origin, dir)
    }

    /// The ray `ray` itself.
    pub(crate) fn of(ray: &Ray) -> Through {
        Through::new(ray.origin, ray.dir.map(|x| if x == 0.0 { vec![] } else { vec![f64::from(x)] }))
    }

    /// The sign of its direction along axis `a`: -1, 0 or 1.
    pub(crate) fn sign(&self, a: usize) -> i8 {
        i8::from(self.near[a] > 0.0) - i8::from(self.near[a] < 0.0)
    }

    /// Where along axis `b` it meets the plane at `p` along axis `a`, rounded: only to pass over
    /// at once what lies far from there.
    #[inline]
    pub(crate) fn about(&self, (a, p): (usize, i32), b: usize) -> f64 {
        let from = f64::from(p) - f64::from(self.origin[a]);
        f64::from(self.origin[b]) + from * self.slopes[a][b]
    }

    /// Where it is at the plane at `p` along axis `a`, which it does not run along, without
    /// rounding: along axis `b` beyond `q` (1), before it (-1), or on the line where the two planes
    /// cross (0): the sign of `(p - o_a) d_b - (q - o_b) d_a`, times that of `d_a`.
    pub(crate) fn past(&self, (a, p): (usize, i32), (b, q): (usize, i32)) -> i8 {
        // Of f64 values each rounded a few times at most, sides further apart than this are told
        // apart at once, only for speed.
        let from = |k: usize, at: i32| f64::from(at) - f64::from(self.origin[k]);
        let (l, r) = (from(a, p) * self.near[b], from(b, q) * self.near[a]);
        let sign = |x: f64| i8::from(x > 0.0) - i8::from(x < 0.0);
        if (l - r).abs() > 1e-12 * l.abs().max(r.abs()) {
            return sign(l - r) * self.sign(a);
        }
        let mut sum = vec![];
        let mut add = |side: f64, at: i32, k: usize, dir: &[f64]| {
            for &d in dir {
                for x in [f64::from(at), -f64::from(self.origin[k])] {
                    product(side * x, d).into_iter().for_each(|x| grow(&mut sum, x));
                }
            }
        };
        add(1.0, p, a, &self.dir[b]);
        add(-1.0, q, b, &self.dir[a]);
        sum.last().map_or(0, |&x| sign(x)) * self.sign(a)
    }

    /// How far from its origin `at`, a point on it but for rounding, lies, in lengths of a
    /// direction `dir` along it.
    pub(crate) fn gone(&self, at: [f32; 3], dir: [f32; 3]) -> f64 {
        let d = dir.map(f64::from);
        dot(sub(at.map(f64::from), self.origin.map(f64::from)), d) / dot(d, d)
    }

    /// Whether it meets an edge of the cell grid, two planes at once, within `reach` ahead: what
    /// lies there is not asked. Only for speed: where it meets none, all its sides are one.
    pub(crate) fn meets_an_edge(&self, reach: f32) -> bool {
        let length = dot(self.near, self.near).sqrt();
        (0..3).filter(|&a| self.sign(a) != 0).any(|a| {
            let (from, sign) = (f64::from(self.origin[a]), f64::from(self.sign(a)));
            let far = (f64::from(reach) * (self.near[a] / length).abs()).ceil().min(FARTHEST) as i32 + 1;
            let start = if sign > 0.0 { from.ceil() } else { from.floor() } as i32;
            (0..far).map(|k| start + k * i32::from(self.sign(a))).any(|p| {
                (0..3).filter(|&b| b != a).any(|b| {
                    let at = self.about((a, p), b);
                    (at - at.round()).abs() < 1e-6 && self.past((a, p), (b, at.round() as i32)) == 0
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line met exactly is told from one a rounding step of f32 beside it, by a direction of
    /// one number a coordinate and by one summed of several that no f64 holds.
    #[test]
    fn a_line_met_exactly_is_told_from_one_beside_it() {
        let ray = |x: f32| Through::of(&Ray { origin: [1.0, 2.5, -9.7], dir: [x, 1.5, 7.3] });
        assert!(ray(4.0).past((0, 5), (1, 4)) == 0);
        assert!(ray(4.0f32.next_up()).past((0, 5), (1, 4)) == -1);
        let from = [0.0; 3];
        let twelfth = |x: f32| Through::along(from, &[([x, 1.0, 0.0], 12.0, 0.1)]);
        assert!(twelfth(0.25).past((0, 1), (1, 4)) == 0);
        assert!(twelfth(1.0 / 3.0).past((0, 1), (1, 3)) == -1);
        let aside = [([1.0, 1.0, 0.0], 1.0, 0.1), ([1.0, 0.0, 0.0], 1.0, 1e-25)];
        assert!(Through::along(from, &aside).past((0, 1), (1, 1)) == -1);
    }
}
