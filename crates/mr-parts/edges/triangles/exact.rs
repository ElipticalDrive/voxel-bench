//! The exact sides of a ray at a triangle's edges against whole-number arithmetic, at every
//! scale of `f32` (subnormal to near the largest), and a ray through an edge off any grid.
use super::{sides, within};
use crate::random::hash;

/// `det[d, x - o, y - o]` of numbers on the grid of 2^-10, in whole numbers.
fn exact(o: [f32; 3], d: [f32; 3], x: [f32; 3], y: [f32; 3]) -> i32 {
    let w = |v: [f32; 3]| v.map(|c| (c * 1024.0) as i128);
    let (o, d, x, y) = (w(o), w(d), w(x), w(y));
    let (a, b) = ([0, 1, 2].map(|k| x[k] - o[k]), [0, 1, 2].map(|k| y[k] - o[k]));
    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let det = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
    det.signum() as i32
}

#[test]
fn sides_are_exact_at_every_scale() {
    let mut zeros = 0;
    for n in 0..20000u32 {
        let r = |k: u32| hash(n * 16 + k);
        // Few bits now and then, so many points lie on an edge.
        let coarse = r(15).is_multiple_of(2);
        let v = |k: u32| [0, 1, 2].map(|a| {
            let w = r(k + a);
            let m = if coarse { (w % 9) as i32 - 4 } else { (w % (1 << 14)) as i32 - (1 << 13) };
            m as f32 / if coarse { 1.0 } else { 1024.0 }
        });
        let (o, d, a, b, c) = (v(0), v(3), v(6), v(9), v(12));
        let want = [(a, c), (b, a), (c, b)].map(|(x, y)| exact(o, d, x, y));
        zeros += want.iter().filter(|s| **s == 0).count();
        // Points scaled by 2^p, the direction by 2^q: the signs stay.
        for (p, q) in [(0, 0), (-130, 5), (110, -120), (-120, -20), (120, 0)] {
            // By powers of two within f32's range, each step exact.
            let by = |e: i32| if e < 0 { 0.5 } else { 2.0 };
            let s = |v: [f32; 3], e: i32| {
                v.map(|x| (0..e.unsigned_abs()).fold(x, |x, _| x * by(e)))
            };
            let got = sides(s(o, p), s(d, q), [s(a, p), s(b, p), s(c, p)]);
            assert_eq!(got, want, "{n} at 2^{p}, 2^{q}: {o:?} {d:?} {a:?} {b:?} {c:?}");
        }
    }
    assert!(zeros > 500, "{zeros} on an edge");
}

/// A ray in the plane y = 10 through the triangle's edge from (-1, 10, 4) to (2, 10, 4), its
/// other coordinates off any grid: rounded barycentric coordinates miss it.
#[test]
fn a_ray_through_an_edge_off_the_grid_meets_it() {
    let (o, d) = ([3.811_250_7, 10.0, -11.502_34], [-0.450_130_46, 0.0, 2.518_184_7]);
    let tri = [[-1.0, 7.0, 4.0], [-1.0, 10.0, 4.0], [2.0, 10.0, 4.0]];
    let s = sides(o, d, tri);
    assert!(s.contains(&0), "{s:?}");
    assert!(within(s, true).is_some() && within(s, false).is_none(), "{s:?}");
}
