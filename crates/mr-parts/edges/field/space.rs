//! The space a colour is judged in where a filter compares it with its neighbours, the knob
//! `space` ([`KNOB`]) of the filter and its reference alike: RGB as given, or YCoCg (Malvar,
//! Sullivan, 2003: luma `r/4 + g/2 + b/4` and the chromas `r/2 - b/2`, `-r/4 + g/2 - b/4`),
//! whose axes fit a neighbourhood's colours tighter. Each coordinate is the sum of terms, each a
//! channel scaled by a power of two and so exact in f32 ([`Space::terms`], the first
//! [`Space::width`] of them); a colour comes back from its coordinates by the signs of
//! [`Space::back`]. Written once for every filter and reference: the terms and signs in Rust
//! and WGSL ([`space_wgsl!`]), the coordinates in f64 ([`Space::to`], [`Space::from`]), and the
//! mean, the squared distances and the colour back in double-f32 ([`mean`], [`off`],
//! [`variance`], [`Space::colour`]; WGSL [`space_double_wgsl!`]). A further space is a variant
//! here, its mode, its terms and signs in each form, and its known answers.
use crate::double::{self, Double};
use crate::image::Rgb;
use mr_core::{KnobDecl, Mode};

/// The modes of the knob `space`.
pub const MODES: [Mode; 2] = [Mode { value: 0.0, name: "rgb" }, Mode { value: 1.0, name: "ycocg" }];

/// The knob `space`: the space a colour is judged in, stated by a filter and its reference.
pub const KNOB: KnobDecl = KnobDecl {
    name: "space",
    default: Some(0.0),
    doc: "the space the colours are compared in: 0 rgb (the channels as given), 1 ycocg (luma and two chromas)",
    modes: &MODES,
    ..KnobDecl::NONE
};

/// A space of colours, as the knob `space` picks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Rgb,
    YCoCg,
}

impl Space {
    /// The space the knob's value picks: 1 YCoCg, any other value RGB.
    pub fn of(v: f64) -> Space {
        if v == 1.0 { Space::YCoCg } else { Space::Rgb }
    }
    /// How many of [`Space::terms`] each coordinate has (the rest are 0).
    #[inline]
    pub fn width(self) -> usize {
        match self {
            Space::Rgb => 1,
            Space::YCoCg => 3,
        }
    }
    /// The terms of each of colour `c`'s three coordinates, each exact in f32: the coordinate is
    /// their sum.
    #[inline]
    pub fn terms(self, c: &Rgb) -> [[f32; 3]; 3] {
        let [r, g, b] = c.0;
        match self {
            Space::Rgb => [[r, 0.0, 0.0], [g, 0.0, 0.0], [b, 0.0, 0.0]],
            Space::YCoCg => [[r / 4.0, g / 2.0, b / 4.0], [r / 2.0, -b / 2.0, 0.0], [-r / 4.0, g / 2.0, -b / 4.0]],
        }
    }
    /// Per channel, the sign of each coordinate in it: channel `i` is `sum_k back[i][k] y_k`.
    #[inline]
    pub fn back(self) -> [[f32; 3]; 3] {
        match self {
            Space::Rgb => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Space::YCoCg => [[1.0, 1.0, -1.0], [1.0, 0.0, 1.0], [1.0, -1.0, -1.0]],
        }
    }
    /// The coordinates of colour `c`, in f64 (exact but for an overflow).
    pub fn to(self, c: &Rgb) -> [f64; 3] {
        let [r, g, b] = c.map(f64::from);
        match self {
            Space::Rgb => [r, g, b],
            Space::YCoCg => [r / 4.0 + g / 2.0 + b / 4.0, r / 2.0 - b / 2.0, -r / 4.0 + g / 2.0 - b / 4.0],
        }
    }
    /// The colour of coordinates `y`, in f64.
    pub fn from(self, y: [f64; 3]) -> [f64; 3] {
        match self {
            Space::Rgb => y,
            Space::YCoCg => [y[0] + y[1] - y[2], y[0] + y[2], y[0] - y[1] - y[2]],
        }
    }
    /// The colour of coordinates `y` held in double-f32, each channel the sum of its signed
    /// coordinates rounded once to f32.
    #[inline]
    pub fn colour(self, y: [Double; 3]) -> Rgb {
        let back = self.back();
        Rgb([0, 1, 2].map(|i| {
            let mut sum: Option<Double> = None;
            for k in 0..3 {
                let t = if back[i][k] > 0.0 { y[k] } else if back[i][k] < 0.0 { double::neg(y[k]) } else { continue };
                sum = Some(sum.map_or(t, |s| double::add(s, t)));
            }
            double::narrow(sum.unwrap_or_default())
        }))
    }
}

/// The sum of the first `width` of `terms` less `mean`, in double-f32: a coordinate's distance
/// from `mean`.
#[inline]
pub fn off(terms: &[f32; 3], width: usize, mean: Double) -> Double {
    terms[..width].iter().fold(double::neg(mean), |d, &t| double::add_f32(d, t))
}

/// The mean of coordinate `k` of `near`, each pixel's terms ([`Space::terms`]) of which the
/// first `width` count, in double-f32.
#[inline]
pub fn mean(near: &[[[f32; 3]; 3]], k: usize, width: usize) -> Double {
    let mut s = Double::default();
    for t in near {
        for &x in &t[k][..width] {
            s = double::add_f32(s, x);
        }
    }
    double::quotient(s, Double::of(near.len() as f32))
}

/// The mean squared distance of coordinate `k` of `near` from `mean`, as [`mean`] reads them.
#[inline]
pub fn variance(near: &[[[f32; 3]; 3]], k: usize, width: usize, mean: Double) -> Double {
    let mut s = Double::default();
    for t in near {
        let d = off(&t[k], width, mean);
        s = double::add(s, double::mul(d, d));
    }
    double::quotient(s, Double::of(near.len() as f32))
}

/// The WGSL of [`Space`], statement for statement the Rust, the space given as the knob's value
/// `space`: `fn $self.space_width(space: f32) -> i32`, `fn $self.space_terms(c: vec3<f32>,
/// space: f32) -> mat3x3<f32>` (column `k` the terms of coordinate `k`) and `fn
/// $self.space_back(space: f32) -> mat3x3<f32>` (column `i` the signs of channel `i`).
macro_rules! space_wgsl {
    () => {
        "
fn $self.space_width(space: f32) -> i32 {
    if space == 1.0 { return 3; }
    return 1;
}
fn $self.space_terms(c: vec3<f32>, space: f32) -> mat3x3<f32> {
    if space == 1.0 {
        return mat3x3<f32>(
            vec3<f32>(c.x / 4.0, c.y / 2.0, c.z / 4.0),
            vec3<f32>(c.x / 2.0, -c.z / 2.0, 0.0),
            vec3<f32>(-c.x / 4.0, c.y / 2.0, -c.z / 4.0));
    }
    return mat3x3<f32>(vec3<f32>(c.x, 0.0, 0.0), vec3<f32>(c.y, 0.0, 0.0), vec3<f32>(c.z, 0.0, 0.0));
}
fn $self.space_back(space: f32) -> mat3x3<f32> {
    if space == 1.0 {
        return mat3x3<f32>(vec3<f32>(1.0, 1.0, -1.0), vec3<f32>(1.0, 0.0, 1.0), vec3<f32>(1.0, -1.0, -1.0));
    }
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
}
"
    };
}
pub(crate) use space_wgsl;

/// The WGSL of [`off`], [`mean`], [`variance`] and [`Space::colour`] over nine pixels' terms
/// (`array<mat3x3<f32>, 9>`), with [`space_wgsl!`] and [`crate::double::double_wgsl!`]:
/// `fn $self.space_off(t: vec3<f32>, width: i32, mean: vec2<f32>) -> vec2<f32>`,
/// `fn $self.space_mean(near: array<mat3x3<f32>, 9>, k: i32, width: i32) -> vec2<f32>`,
/// `fn $self.space_variance(near, k, width, mean: vec2<f32>) -> vec2<f32>` and
/// `fn $self.space_colour(y: array<vec2<f32>, 3>, space: f32) -> vec3<f32>`.
macro_rules! space_double_wgsl {
    () => {
        "
fn $self.space_off(t: vec3<f32>, width: i32, mean: vec2<f32>) -> vec2<f32> {
    var d = $self.df_neg(mean);
    for (var j = 0; j < width; j++) { d = $self.df_add_f32(d, t[j]); }
    return d;
}
fn $self.space_mean(near: array<mat3x3<f32>, 9>, k: i32, width: i32) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var n = 0; n < 9; n++) {
        for (var j = 0; j < width; j++) { s = $self.df_add_f32(s, near[n][k][j]); }
    }
    return $self.df_quotient(s, vec2<f32>(9.0, 0.0));
}
fn $self.space_variance(near: array<mat3x3<f32>, 9>, k: i32, width: i32, mean: vec2<f32>) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var n = 0; n < 9; n++) {
        let d = $self.space_off(near[n][k], width, mean);
        s = $self.df_add(s, $self.df_mul(d, d));
    }
    return $self.df_quotient(s, vec2<f32>(9.0, 0.0));
}
fn $self.space_colour(y: array<vec2<f32>, 3>, space: f32) -> vec3<f32> {
    let back = $self.space_back(space);
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        var s = vec2<f32>(0.0);
        var first = true;
        for (var k = 0; k < 3; k++) {
            var t = y[k];
            if back[i][k] < 0.0 { t = $self.df_neg(t); }
            if back[i][k] != 0.0 {
                if first { s = t; } else { s = $self.df_add(s, t); }
                first = false;
            }
        }
        c[i] = $self.df_narrow(s);
    }
    return c;
}
"
    };
}
pub(crate) use space_double_wgsl;

#[cfg(test)]
mod tests {
    use super::Space;
    use crate::image::Rgb;

    /// Each space's terms sum to its f64 coordinates, and its signs take them back to the colour.
    #[test]
    fn terms_and_signs_agree_with_the_coordinates() {
        for space in super::MODES.map(|m| Space::of(m.value)) {
            for c in [[1.0_f32, 0.0, 0.0], [0.25, 0.5, 2.0], [-1.0, 3.0, 0.125]] {
                let c = Rgb(c);
                let to = space.to(&c);
                let terms = space.terms(&c);
                for k in 0..3 {
                    assert_eq!(terms[k].iter().map(|&t| f64::from(t)).sum::<f64>(), to[k], "{space:?} {c:?} {k}");
                    assert!(terms[k][space.width()..].iter().all(|&t| t == 0.0));
                }
                let back = space.back();
                let from = space.from(to);
                for i in 0..3 {
                    assert_eq!((0..3).map(|k| f64::from(back[i][k]) * to[k]).sum::<f64>(), from[i]);
                    assert_eq!(from[i], f64::from(c[i]), "{space:?} {c:?} {i}");
                }
            }
        }
    }
}
