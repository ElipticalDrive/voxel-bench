//! Exact answers for the checks of ray queries over triangles: whole numbers, no rounding.

use std::cmp::Ordering;

use mr_core::Ray;

/// How many binary places `x` has after the point.
pub fn places(x: f32) -> i32 {
    (0..160).find(|&k| (f64::from(x) * 2f64.powi(k)).fract() == 0.0).unwrap()
}

/// `a / b` against `c / d` (`b`, `d` above 0, `a`, `c` not below), exactly: by their whole parts,
/// then the remainders' reciprocals reversed.
pub fn compare(a: i128, b: i128, c: i128, d: i128) -> Ordering {
    match ((a / b).cmp(&(c / d)), a % b, c % d) {
        (Ordering::Equal, 0, 0) => Ordering::Equal,
        (Ordering::Equal, 0, _) => Ordering::Less,
        (Ordering::Equal, _, 0) => Ordering::Greater,
        (Ordering::Equal, r, s) => compare(d, s, b, r),
        (o, ..) => o,
    }
}

/// Where the ray meets the triangle (ten words), as a numerator and a denominator above 0:
/// exact, in whole numbers, every coordinate scaled by a power of two that makes them whole.
/// Edges included, its plane not.
pub fn met((ray, tmax): &(Ray, f32), tri: &[u32; 10]) -> Option<(i128, i128)> {
    let corners: Vec<f32> = tri[..9].iter().map(|w| f32::from_bits(*w)).collect();
    let all = ray.origin.iter().chain(&ray.dir).chain([tmax]).chain(&corners);
    let scale = 2f64.powi(all.map(|x| places(*x)).max().unwrap());
    let whole = |x: f32| (f64::from(x) * scale) as i128;
    let corner = |c: usize| [0, 1, 2].map(|a| whole(corners[3 * c + a]));
    let sub = |a: [i128; 3], b: [i128; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let cross = |a: [i128; 3], b: [i128; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let dot = |a: [i128; 3], b: [i128; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (o, d) = (ray.origin.map(whole), ray.dir.map(whole));
    let (e1, e2, s) = (sub(corner(1), corner(0)), sub(corner(2), corner(0)), sub(o, corner(0)));
    let (p, q) = (cross(d, e2), cross(s, e1));
    let det = dot(e1, p);
    let side = det.signum();
    let (u, v, t, det) = (dot(s, p) * side, dot(d, q) * side, dot(e2, q) * side, det.abs());
    // t / det is the distance in units of the direction; t is scaled thrice, `tmax` once.
    let within = t * whole(1.0) <= whole(*tmax) * det;
    (det > 0 && u >= 0 && v >= 0 && u + v <= det && t >= 0 && within).then_some((t, det))
}
