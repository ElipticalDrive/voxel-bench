//! The places of a zoom blur, written once for the radial blur and its reference: its knobs
//! ([`KNOBS`]: `samples`, `strength`, the centre `x`, `y`), read as whole numbers as the WGSL
//! reads them ([`Radial::of`]), the centre's pixel ([`Radial::centre`]), each sample's whole
//! offset along the line to the centre by integer arithmetic ([`step`]) and, for the reference,
//! the blurred pixel by another way ([`reference`]: the offsets in f64, the window's indices in
//! i64, the mean by [`super::mean::rounded`]).
//!
//! The rule: `strength` is taken in 256ths (`S = floor(256 strength)`, 0 ..= 256), the centre in
//! 65536ths of the frame (`C = floor(65536 x)`, its pixel `floor(C w / 65536)`, at most `w - 1`;
//! alike in y). With `d` the distance from the pixel to the centre's along an axis and `n` the
//! samples, sample `i` (0 ..= n - 1) lies `round(d S i / (256 (n - 1)))` pixels towards the
//! centre, a half rounding away from the pixel (towards the centre): sample 0 is the pixel
//! itself, the last `S / 256` of the way. Every place lies between the pixel and the centre's
//! pixel, inside the frame.
use mr_core::{KnobDecl, Knobs};

use crate::image::Rgb;

/// The most samples.
pub(crate) const MOST: u32 = 16;

/// The knobs of a zoom blur.
pub const KNOBS: [KnobDecl; 4] = [
    KnobDecl {
        name: "samples",
        default: 8.0,
        doc: "how many pixels are averaged along the line to the centre, 1 to 16 (whole; held to 1 to 16, the samples its exact mean is sized for); 1 the input given back",
        range: Some((1.0, 16.0)),
        kind: mr_core::Numbers::Whole,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "strength",
        default: 0.25,
        doc: "the share of the way to the centre the samples cover, 0 to 1 in 256ths (clamped); 0 the input given back",
        range: Some((0.0, 1.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "x",
        default: 0.5,
        doc: "the centre's place across the frame, 0 (left) to 1 (right), in 65536ths (clamped)",
        range: Some((0.0, 1.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "y",
        default: 0.5,
        doc: "the centre's place down the frame, 0 (top) to 1 (bottom), in 65536ths (clamped)",
        range: Some((0.0, 1.0)),
        ..KnobDecl::NONE
    },
];

/// The knobs as the blur reads them, whole numbers.
#[derive(Debug)]
pub(crate) struct Radial {
    /// 1 ..= [`MOST`].
    pub samples: u32,
    /// The strength in 256ths, 0 ..= 256.
    pub share: u32,
    /// The centre in 65536ths of the frame, 0 ..= 65536 each.
    pub centre: [u32; 2],
}

impl Radial {
    /// The knobs `k` as read in f32, as the WGSL reads them.
    pub fn of(k: &Knobs) -> Radial {
        let part = |v: f64, n: f32| ((v as f32).clamp(0.0, 1.0) * n).floor() as u32;
        Radial {
            samples: super::window::whole(k.get("samples"), 1, MOST),
            share: part(k.get("strength"), 256.0),
            centre: [part(k.get("x"), 65536.0), part(k.get("y"), 65536.0)],
        }
    }

    /// The centre's pixel in a frame `size` large (each side below 65536).
    #[inline]
    pub fn centre(&self, size: [u32; 2]) -> [u32; 2] {
        [0, 1].map(|a| ((self.centre[a] * size[a]) >> 16).min(size[a].saturating_sub(1)))
    }

    /// The divisor of the offsets, `256 (samples - 1)`, 1 for one sample.
    #[inline]
    pub(crate) fn den(&self) -> i32 {
        (256 * (self.samples as i32 - 1)).max(1)
    }
}

/// The offset of sample `i` towards a centre `d` pixels away along an axis, with the strength
/// `s` in 256ths and the divisor `den` ([`Radial::den`]): `round(d s i / den)`, a half away
/// from 0, in i32 (|d| below 65536). The scalar side of the WGSL `$self.step`.
#[inline]
pub fn step(d: i32, s: i32, i: i32, den: i32) -> i32 {
    let q = (2 * d.abs() * s * i + den) / (2 * den);
    if d < 0 { -q } else { q }
}

/// The reference's blurred pixel `x`, `y` of `colours` in a frame `w` x `h`: the centre's
/// pixel by f64, each sample's offset `d s i / (n - 1)` (`s` the strength in 256ths as an f64
/// fraction; the product exact, one quotient) rounded by `f64::round`, its colour by an index
/// clamped in i64 (one past the colours' end black), per channel the mean of the samples by
/// [`super::mean::rounded`].
pub fn reference(colours: &[Rgb], [w, h]: [i64; 2], x: i64, y: i64, r: &Radial) -> Rgb {
    let centre = |c: u32, n: i64| ((f64::from(c) / 65536.0 * n as f64).floor() as i64).min(n - 1);
    let (cx, cy) = (centre(r.centre[0], w), centre(r.centre[1], h));
    let (s, n) = (f64::from(r.share) / 256.0, i64::from(r.samples));
    let offset = |d: i64, i: i64| {
        if n == 1 { 0 } else { (d as f64 * s * i as f64 / (n - 1) as f64).round() as i64 }
    };
    let mut values: [Vec<(f32, i32)>; 3] = Default::default();
    for i in 0..n {
        let (px, py) = (x + offset(cx - x, i), y + offset(cy - y, i));
        let index = (py.clamp(0, h - 1) * w + px.clamp(0, w - 1)) as usize;
        let c = colours.get(index).copied().unwrap_or_default();
        (0..3).for_each(|k| values[k].push((c[k], 1)));
    }
    Rgb(values.map(|v| super::mean::rounded(&v)))
}
