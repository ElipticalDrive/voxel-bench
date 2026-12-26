//! The directions a mean over all of them is taken over, where a reference states the truth
//! beside its contract: one fixed set, evenly spread, the same for every point and every reader.
use std::sync::LazyLock;

use crate::random;

/// How many: twice as many move no truth taken over them among random cells by a sixteenth, half
/// the least step between two answers of a technique casting its most rays for openness (eighths),
/// and the light's by no more: by 0.035 and 0.025 at most, 0.009 and 0.008 in the root of the mean
/// square (half as many: 0.055 and 0.040).
const COUNT: usize = 256;

/// `count` points of the unit sphere, evenly spread: a golden spiral, of equal steps in height.
fn sphere(count: usize) -> Vec<[f32; 3]> {
    let turn = (5f64.sqrt() - 1.0) / 2.0;
    let at = |i: usize| ((i as f64 + 0.5) / count as f64, (i as f64 * turn).fract());
    (0..count).map(at).map(|(u, v)| random::direction(u as f32, v as f32)).collect()
}

/// The unit direction into the side a surface oriented `n` (a unit vector) looks to that the point
/// `s` of the sphere stands for: along n + s, so points spread evenly over the sphere give
/// directions as dense as the cosine of their angle to n. `s` itself where there is no orientation.
fn turned(n: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    if n == [0.0; 3] {
        return s;
    }
    let d = [0, 1, 2].map(|k| f64::from(n[k]) + f64::from(s[k]));
    let len = d.iter().map(|c| c * c).sum::<f64>().sqrt();
    if len > 0.0 { d.map(|c| (c / len) as f32) } else { n }
}

/// The directions about the orientation `n`, unit vectors as dense as the cosine of their angle to
/// it, so that a plain mean over them is the cosine-weighted one; over the whole sphere evenly where
/// `n` is no orientation.
pub(crate) fn about(n: [f32; 3]) -> impl ExactSizeIterator<Item = [f32; 3]> {
    static SPHERE: LazyLock<Vec<[f32; 3]>> = LazyLock::new(|| sphere(COUNT));
    SPHERE.iter().map(move |&s| turned(n, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::{hash, unit};

    /// The mean of `f` over the set of `count` directions about `n`.
    fn mean(count: usize, n: [f32; 3], f: impl Fn([f32; 3]) -> f64) -> f64 {
        sphere(count).into_iter().map(|s| f(turned(n, s))).sum::<f64>() / count as f64
    }

    const SIDES: [[f32; 3]; 4] = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.6, 0.0, -0.8]];

    /// Unit vectors, all into the side looked to, and the integrals known by hand: of the cosine
    /// 2/3 (even over the side it would be 1/2), of the part within 60 degrees 3/4; with no
    /// orientation of the height 0 and of its square 1/3.
    #[test]
    fn the_directions_are_as_dense_as_the_cosine() {
        for n in SIDES {
            let cos = |d: [f32; 3]| (0..3).map(|k| f64::from(n[k]) * f64::from(d[k])).sum::<f64>();
            for d in about(n) {
                let len = d.iter().map(|&c| f64::from(c).powi(2)).sum::<f64>();
                assert!((len - 1.0).abs() < 1e-6 && cos(d) > 0.0, "{d:?} about {n:?}");
            }
            assert!((mean(COUNT, n, cos) - 2.0 / 3.0).abs() < 1e-3, "{n:?}");
            assert!((mean(COUNT, n, |d| f64::from(u8::from(cos(d) > 0.5))) - 0.75).abs() < 0.01, "{n:?}");
        }
        let (height, square) = (mean(COUNT, [0.0; 3], |d| f64::from(d[1])), mean(COUNT, [0.0; 3], |d| f64::from(d[1]).powi(2)));
        assert!(height.abs() < 1e-6 && (square - 1.0 / 3.0).abs() < 1e-4, "{height}, {square}");
    }

    /// Among random cells, a quarter of them solid, each of a brightness of its own: how far the
    /// share of directions meeting none near, and the mean of what is met, move from `count` to
    /// twice as many: the largest and the root of the mean square over points and sides.
    fn moved(count: usize) -> [[f64; 2]; 2] {
        let brightness = |c: [i32; 3]| {
            let w = c.iter().fold(7, |s, &x| hash(s ^ x as u32));
            w.is_multiple_of(4).then(|| f64::from(unit(hash(w))))
        };
        let mut off = [[0.0f64; 2]; 2];
        let points = 256u32;
        for i in 0..points {
            let n = SIDES[i as usize % 4];
            let r = |k| unit(hash(hash(i) ^ k));
            // Off a face of a cell as the probes' points are: the cell it looks into may be solid.
            let p = [0, 1, 2].map(|k| (8.0 * r(k as u32)).floor() + if n[k] == 0.0 { r(3 + k as u32) } else if n[k] > 0.0 { 1e-3 } else { 0.999 });
            let met = |d: [f32; 3]| (0..160).map(|s| s as f32 * 0.05).find_map(|t| Some((t, brightness([0, 1, 2].map(|k| (p[k] + d[k] * t).floor() as i32))?)));
            let open = |d| f64::from(u8::from(met(d).is_none_or(|(t, _)| t > 3.46)));
            let light = |d| met(d).map_or(1.0, |(_, b)| b);
            let by = [(mean(count, n, open) - mean(2 * count, n, open)).abs(), (mean(count, n, light) - mean(2 * count, n, light)).abs()];
            for (o, d) in off.iter_mut().zip(by) {
                *o = [o[0].max(d), o[1] + d * d];
            }
        }
        off.map(|[most, squares]| [most, (squares / f64::from(points)).sqrt()])
    }

    #[test]
    fn twice_as_many_directions_move_no_truth_by_what_a_score_tells() {
        let by = moved(COUNT);
        assert!(by.iter().all(|[most, _]| *most < 1.0 / 16.0), "[largest, rms] of openness and light: {by:?}");
    }
}
