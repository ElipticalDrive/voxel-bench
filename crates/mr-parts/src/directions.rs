//! Directions about a surface's orientation, as dense as the cosine of their angle to it: the fixed
//! set a mean over all of them is taken over, where a reference states the truth beside its contract
//! ([`about`]), the few of an occlusion technique ([`occlusion`]), and what turns any point of
//! the sphere into one ([`turned`]).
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
/// directions as dense as the cosine of their angle to n. `s` itself where there is no orientation,
/// `n` where s is opposite to it. The length of n + s is sqrt(2 (1 + n . s)), both being unit
/// vectors, so along an axis every step is one a device rounds alike ([`occlusion_wgsl!`]). Where s
/// is so nearly opposite that 1 + n . s keeps few digits, it is measured by its components.
#[inline]
pub(crate) fn turned(n: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    if n == [0.0; 3] {
        return s;
    }
    let d = [0, 1, 2].map(|k| n[k] + s[k]);
    let mut square = 2.0 * (1.0 + (n[0] * s[0] + n[1] * s[1] + n[2] * s[2]));
    if square < 0.0625 {
        square = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    }
    if square == 0.0 {
        return n;
    }
    let over = (1.0 / square).sqrt();
    d.map(|c| c * over)
}

/// `$m!` given eight points of the unit sphere: their heights along y the middles of eight equal
/// steps, along x and z nearly so, no two near each other nor opposite; in an order in which the
/// first few are spread too. One list for Rust and WGSL.
macro_rules! eight {
    ($($m:tt)*) => {
        $($m)*! {
            [0.167001, 0.875, -0.454407], [0.39498, -0.125, -0.910146], [0.661545, 0.375, 0.649409], [0.773665, -0.625, 0.104007],
            [-0.664108, 0.625, 0.410288], [-0.142382, -0.375, 0.916025], [-0.806621, 0.125, -0.5777], [-0.459766, -0.875, -0.151627]
        }
    };
}
pub(crate) use eight;

macro_rules! points {
    ($($p:expr),*) => { [$($p),*] };
}
const EIGHT: [[f32; 3]; 8] = eight!(points);

/// The length of the directions [`occlusion`] gives: a cube's diagonal.
pub(crate) const DIAGONAL: f32 = 1.732_050_8;

/// Occlusion ray `i` of `rays` (1 to 8) off a surface oriented `n`, [`DIAGONAL`] long. Of up to four:
/// the cube's diagonal i (per axis x, y, z, -1 where bit 0, 1, 2 of i is set, else 1), negated where
/// it points behind the surface. The other four diagonals are their opposites and would be the same
/// rays again, so of more, each is one of [`eight!`] points [`turned`] about n: all different
/// whatever n, their heights spread by the cosine.
#[inline]
pub(crate) fn occlusion(rays: u32, i: u32, n: [f32; 3]) -> [f32; 3] {
    if rays > 4 {
        return turned(n, EIGHT[i as usize & 7]).map(|c| c * DIAGONAL);
    }
    let e = [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 });
    if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x: f32| -x) } else { e }
}

macro_rules! points_wgsl {
    ($([$x:literal, $y:literal, $z:literal]),*) => { concat!($("vec3<f32>(", $x, ", ", $y, ", ", $z, "),"),*) };
}
pub(crate) use points_wgsl;

/// [`occlusion`] in WGSL for a surface with an orientation, for `concat!`:
/// `fn $self.occlusion(rays: u32, i: u32, n: vec3<f32>) -> vec3<f32>`, holding
/// `divide_wgsl!()` and `root_wgsl!("$self.")` ([`crate::divide`]).
macro_rules! occlusion_wgsl {
    () => {
        concat!(
            $crate::divide::divide_wgsl!(),
            $crate::divide::root_wgsl!("$self."),
            "
fn $self.turned(n: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    let d = n + s;
    var square = 2.0 * (1.0 + (n.x * s.x + n.y * s.y + n.z * s.z));
    if (square < 0.0625) { square = d.x * d.x + d.y * d.y + d.z * d.z; }
    if (square == 0.0) { return n; }
    return d * $self.root($self.divide(1.0, square));
}
fn $self.occlusion(rays: u32, i: u32, n: vec3<f32>) -> vec3<f32> {
    if (rays > 4u) {
        var points = array<vec3<f32>, 8>(", $crate::directions::eight!($crate::directions::points_wgsl), ");
        return $self.turned(n, points[i & 7u]) * 1.7320508;
    }
    // Diagonal i: -1 on each axis whose bit of i is set, turned to the surface's side.
    var e = vec3<f32>(1.0);
    if ((i & 1u) != 0u) { e.x = -1.0; }
    if ((i & 2u) != 0u) { e.y = -1.0; }
    if ((i & 4u) != 0u) { e.z = -1.0; }
    if (n.x * e.x + n.y * e.y + n.z * e.z < 0.0) { e = -e; }
    return e;
}
"
        )
    };
}
pub(crate) use occlusion_wgsl;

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
                assert!((len - 1.0).abs() < 1e-5 && cos(d) > 0.0, "{d:?} about {n:?}");
            }
            assert!((mean(COUNT, n, cos) - 2.0 / 3.0).abs() < 1e-3, "{n:?}");
            assert!((mean(COUNT, n, |d| f64::from(u8::from(cos(d) > 0.5))) - 0.75).abs() < 0.01, "{n:?}");
        }
        let (height, square) = (mean(COUNT, [0.0; 3], |d| f64::from(d[1])), mean(COUNT, [0.0; 3], |d| f64::from(d[1]).powi(2)));
        assert!(height.abs() < 1e-6 && (square - 1.0 / 3.0).abs() < 1e-4, "{height}, {square}");
    }

    /// At every setting of an occlusion technique the rays are all different, each of a diagonal's
    /// length and into the side looked to, in orientations along the axes and between them, a
    /// diagonal's own and one opposite to a point among them.
    #[test]
    fn occlusion_rays_are_all_different() {
        let third = 1.0 / 3f32.sqrt();
        let any = (0..200).map(|i| random::direction(unit(hash(i)), unit(hash(!i))));
        let axes = (0..6).map(|i| [0, 1, 2].map(|k| if k != i / 2 { 0.0 } else if i % 2 == 0 { 1.0 } else { -1.0 }));
        for n in axes.chain(SIDES).chain([[third; 3], [-third, third, -third], EIGHT[2].map(|c| -c)]).chain(any) {
            for rays in 1..=8 {
                let all: Vec<_> = (0..rays).map(|i| occlusion(rays, i, n)).collect();
                for (i, a) in all.iter().enumerate() {
                    let (len, along) = ((0..3).map(|k| a[k] * a[k]).sum::<f32>(), (0..3).map(|k| a[k] * n[k]).sum::<f32>());
                    assert!((len - 3.0).abs() < 1e-3 && along >= -1e-6, "ray {i} of {rays} about {n:?}: {a:?}");
                    for b in &all[..i] {
                        assert!((0..3).any(|k| (a[k] - b[k]).abs() > 1e-3), "two of {rays} rays about {n:?} are {a:?}");
                    }
                }
            }
        }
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
