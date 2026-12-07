//! The knobs of the curves over a colour's brightness, stated once for each technique and its
//! reference: `exposure` (each channel multiplied by it before the curve) and the curves' own.
use mr_core::KnobDecl;

/// The knob `exposure` at `default`.
const fn exposure(default: f64) -> KnobDecl {
    KnobDecl { name: "exposure", default, doc: "each channel is multiplied by it before the curve", modes: &[] }
}

/// Hable's filmic curve: `exposure` (his exposure bias 2 by default) and `white` (11.2).
pub const FILMIC: [KnobDecl; 2] = [
    exposure(2.0),
    KnobDecl { name: "white", default: 11.2, doc: "the exposed brightness the curve maps to 1", modes: &[] },
];

/// The Khronos PBR Neutral tone mapper: `exposure` alone (1).
pub const NEUTRAL: [KnobDecl; 1] = [exposure(1.0)];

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
pub fn filmic_channel(c: f32, exposure: f32, top: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    filmic(c * exposure) / top
}
