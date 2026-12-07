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
