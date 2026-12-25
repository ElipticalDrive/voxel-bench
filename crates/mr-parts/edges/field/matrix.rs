//! A 3x3 matrix taking each element of a colour field to a mix of its three channels, stated
//! once for the technique applying it and its reference: three knobs composed in a stated order
//! into one matrix, in f64 on the host, its entries then rounded to whole numbers of 1 / [`ONE`]
//! ([`stated`]). Those nine whole numbers are the matrix: the technique's scalar code and WGSL
//! take the same words, its reference the same entries.
//!
//! The knobs, applied to a colour in this order: `saturation` s (0 ..= 2), the matrix
//! s I + (1 - s) G, each row of G the family's luma weights ([`super::LUMA`]): 0 grey, 1 no
//! change, 2 twice as far from grey; `hue` h (degrees), the rotation by h about the grey axis
//! (1, 1, 1) / sqrt 3, cos h I + sin h K + (1 - cos h) k k^T (K the cross product with k), a
//! positive turn taking red towards green; `sepia` t (0 ..= 1), (1 - t) I + t [`SEPIA`]. The
//! matrix is sepia times hue times saturation. All three at rest (1, 0, 0) give I exactly.

use super::mean::MOST_WEIGHT;
use mr_core::KnobDecl;

/// The whole numbers of the matrix are of 1 / `ONE`: I is `ONE` on the diagonal.
pub(crate) const ONE: i32 = MOST_WEIGHT / SPREAD;

/// The largest sum of an entry row's sizes, in [`ONE`]s: the technique's exact mean scales its
/// channels by this (a power of two, so exactly) and pads the weights to [`MOST_WEIGHT`].
pub(crate) const SPREAD: i32 = 8;

/// The stated sepia matrix (rows: red, green, blue out of red, green, blue in).
const SEPIA: [[f64; 3]; 3] = [[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]];

type M = [[f64; 3]; 3];

fn product(a: &M, b: &M) -> M {
    let mut p = [[0.0; 3]; 3];
    for (i, row) in p.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    p
}

/// The matrix of the knobs (`saturation` held to 0 ..= 2, `sepia` to 0 ..= 1, `hue` in
/// degrees), each entry rounded to the nearest whole number of 1 / [`ONE`] (halves away from
/// 0). Each row's sizes add up to at most [`SPREAD`] [`ONE`]s (asserted; at most about 6.7).
pub fn stated(saturation: f64, hue: f64, sepia: f64) -> [[i32; 3]; 3] {
    let (s, t) = (saturation.clamp(0.0, 2.0), sepia.clamp(0.0, 1.0));
    let id = |i: usize, j: usize| f64::from(u8::from(i == j));
    let grey: M = std::array::from_fn(|i| std::array::from_fn(|j| s * id(i, j) + (1.0 - s) * f64::from(super::LUMA[j])));
    let (sin, cos) = hue.to_radians().sin_cos();
    let k = 1.0 / 3f64.sqrt();
    let cross = [[0.0, -k, k], [k, 0.0, -k], [-k, k, 0.0]];
    let turn: M = std::array::from_fn(|i| std::array::from_fn(|j| cos * id(i, j) + sin * cross[i][j] + (1.0 - cos) * k * k));
    let tint: M = std::array::from_fn(|i| std::array::from_fn(|j| (1.0 - t) * id(i, j) + t * SEPIA[i][j]));
    let m = product(&tint, &product(&turn, &grey));
    let q = m.map(|row| row.map(|v| (v * f64::from(ONE)).round() as i32));
    for row in &q {
        assert!(row.iter().map(|v| v.abs()).sum::<i32>() <= MOST_WEIGHT, "a row past the spread: {q:?}");
    }
    q
}

/// The knobs of a node applying the matrix.
pub const KNOBS: [KnobDecl; 3] = [
    KnobDecl {
        name: "saturation",
        default: Some(0.5),
        doc: "how far from grey (by the luma weights) each colour is taken, 0 to 2 (clamped): 0 grey, 1 unchanged, 2 twice as far",
        range: Some((0.0, 2.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "hue",
        default: Some(0.0),
        doc: "the turn about the grey axis, in degrees; positive takes red towards green, 120 red to green",
        range: Some((-180.0, 180.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "sepia",
        default: Some(0.0),
        doc: "the blend towards the stated sepia matrix, 0 to 1 (clamped); 0 none",
        range: Some((0.0, 1.0)),
        ..KnobDecl::NONE
    },
];

/// The matrix of a node's knobs ([`KNOBS`]).
pub fn of(k: &mr_core::Knobs) -> [[i32; 3]; 3] {
    stated(k.get("saturation"), k.get("hue"), k.get("sepia"))
}

#[cfg(test)]
mod tests {
    use super::{stated, ONE, SEPIA, SPREAD};

    /// At rest I; saturation 0 every row the luma weights in 2048ths (612, 1202, 233); a third
    /// of a turn red to green, green to blue; sepia 1 the stated matrix in 2048ths.
    #[test]
    fn the_stated_matrices() {
        let one = ONE;
        assert_eq!(stated(1.0, 0.0, 0.0), [[one, 0, 0], [0, one, 0], [0, 0, one]]);
        assert_eq!(stated(0.0, 0.0, 0.0), [[612, 1202, 233]; 3]);
        assert_eq!(stated(1.0, 120.0, 0.0), [[0, 0, one], [one, 0, 0], [0, one, 0]]);
        let sepia = SEPIA.map(|r| r.map(|v| (v * f64::from(ONE)).round() as i32));
        assert_eq!(stated(1.0, 0.0, 1.0), sepia);
        assert_eq!(stated(-5.0, 0.0, 9.0), stated(0.0, 0.0, 1.0));
    }

    /// Over the knobs' whole ranges the rows stay within the spread, with room to spare.
    #[test]
    fn every_row_stays_within_the_spread() {
        let mut most = 0;
        for s in 0..=40 {
            for h in 0..72 {
                for t in 0..=10 {
                    let q = stated(f64::from(s) / 20.0, f64::from(h) * 5.0, f64::from(t) / 10.0);
                    most = most.max(q.iter().map(|r| r.iter().map(|v| v.abs()).sum::<i32>()).max().unwrap());
                }
            }
        }
        assert!(most <= SPREAD * ONE * 7 / 8, "{most}");
    }
}
