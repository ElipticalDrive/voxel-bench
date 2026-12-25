//! The knobs of the curves over a colour's brightness, stated once for each technique and its
//! reference: `exposure` (each channel multiplied by it before the curve) and the curves' own.
use crate::image::Rgb;
use mr_core::KnobDecl;

/// The knob `exposure` at `default`.
const fn exposure(default: f64) -> KnobDecl {
    KnobDecl { name: "exposure", default: Some(default), doc: "each channel is multiplied by it before the curve", ..KnobDecl::NONE }
}

/// Hable's filmic curve: `exposure` (his exposure bias 2 by default) and `white` (11.2).
pub(crate) const FILMIC: [KnobDecl; 2] = [
    exposure(2.0),
    KnobDecl { name: "white", default: Some(11.2), doc: "the exposed brightness the curve maps to 1", ..KnobDecl::NONE },
];

/// The Khronos PBR Neutral tone mapper: `exposure` alone (1).
pub(crate) const NEUTRAL: [KnobDecl; 1] = [exposure(1.0)];

/// Hable's filmic curve f at `x >= 0` as the one fraction
/// x (0.042 x + 0.005) / (x (0.045 x + 0.15) + 0.018), in f32 in this order, each product,
/// sum and quotient one correctly rounded operation: what the technique computes and its
/// reference states.
#[inline]
pub fn filmic(x: f32) -> f32 {
    (x * (0.042 * x + 0.005)) / (x * (0.045 * x + 0.15) + 0.018)
}

/// One channel `c` (negative taken as 0) times `exposure` through [`filmic`], over `top` =
/// f(white).
#[inline]
pub(crate) fn filmic_channel(c: f32, exposure: f32, top: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    filmic(c * exposure) / top
}

/// The Khronos PBR Neutral tone mapper over the colour `c` (negative channels taken as 0) times
/// `exposure`, in f32 in this order, each product, sum and quotient one correctly rounded
/// operation: what the technique computes (its reference states it on its own). No product of three
/// factors (a GPU compiler may regroup one): 6.25 (x x), and the scale taken once.
#[inline]
pub fn neutral(c: Rgb, exposure: f32) -> mr_core::Vec3 {
    let c = c.map(|v| if v > 0.0 { v } else { 0.0 } * exposure);
    let x = c[0].min(c[1].min(c[2]));
    let offset = if x < 0.08 { x - 6.25 * (x * x) } else { 0.04 };
    let c = c.map(|v| v - offset);
    let peak = c[0].max(c[1].max(c[2]));
    if peak < 0.76 {
        return c;
    }
    let top = 1.0 - 0.0576 / (peak + 0.24 - 0.76);
    let s = top / peak;
    let g = 1.0 - 1.0 / (0.15 * (peak - top) + 1.0);
    let (keep, grey) = (1.0 - g, top * g);
    let scale = s * keep;
    c.map(|v| v * scale + grey)
}
