//! What the references of cameras share, written once for them to draw on: vectors in `f64`
//! ([`sub`], [`dot`], [`cross`], [`unit`]), a camera's axes aimed from the eye at the target with y up
//! ([`aimed`]), and the known answer of rays asked at pixels ([`rays`]); and a ray held without
//! rounding ([`Through`]), which tells whether it meets an edge of cells exactly.
use super::Camera;
use crate::mean::grow;
use mr_core::Ray;
use mr_core::known::Expect;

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
pub fn unit(a: V) -> V {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|x| x / l)
}

/// A camera's eye and the three axes of its view.
pub(crate) struct Axes {
    pub eye: V,
    pub forward: V,
    pub right: V,
    pub up: V,
}

/// The axes of a camera looking from `eye` at `target`, y up: right is forward × up.
pub(crate) fn aimed(eye: [f32; 3], target: [f32; 3]) -> Axes {
    let eye = eye.map(f64::from);
    let forward = unit(sub(target.map(f64::from), eye));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    Axes { eye, forward, right, up: cross(right, forward) }
}

/// Rays asked of the camera at pixels of a frame `screen`, each within a millionth of what it
/// must be.
pub fn rays(asked: Vec<([u32; 2], Ray)>, screen: [u32; 2]) -> Expect {
    Expect::asked::<super::Value>(move |cam| {
        let mut wrong = vec![];
        for (px, want) in &asked {
            let got = cam.ray(*px, screen);
            let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-6);
            if !near(got.origin, want.origin) || !near(got.dir, want.dir) {
                wrong.push(format!("pixel {px:?}: {got:?}, not {want:?}"));
            }
        }
        wrong
    })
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

    /// Whether it meets, or would going back, the line where the plane at `p` along axis `a` and
    /// the plane at `q` along axis `b` cross: `(p - o_a) d_b = (q - o_b) d_a`, without rounding.
    pub(crate) fn meets_line(&self, (a, p): (usize, i32), (b, q): (usize, i32)) -> bool {
        // Of f64 values each rounded a few times at most, sides further apart than this are not
        // equal: said at once, only for speed.
        let from = |k: usize, at: i32| f64::from(at) - f64::from(self.origin[k]);
        let (l, r) = (from(a, p) * self.near[b], from(b, q) * self.near[a]);
        if (l - r).abs() > 1e-12 * l.abs().max(r.abs()) {
            return false;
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
        sum.is_empty()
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
        assert!(ray(4.0).meets_line((0, 5), (1, 4)));
        assert!(!ray(f32::from_bits(4.0f32.to_bits() + 1)).meets_line((0, 5), (1, 4)));
        let from = [0.0; 3];
        let twelfth = |x: f32| Through::along(from, &[([x, 1.0, 0.0], 12.0, 0.1)]);
        assert!(twelfth(0.25).meets_line((0, 1), (1, 4)));
        assert!(!twelfth(1.0 / 3.0).meets_line((0, 1), (1, 3)));
        let aside = [([1.0, 1.0, 0.0], 1.0, 0.1), ([1.0, 0.0, 0.0], 1.0, 1e-25)];
        assert!(!Through::along(from, &aside).meets_line((0, 1), (1, 1)));
    }
}
