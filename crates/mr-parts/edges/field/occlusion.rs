//! The knobs of a darkening by the nearer pixels of a window, led by each pixel's distance,
//! written once for screen-space ambient occlusion and its reference: `reach`, `bias`, `range`
//! and `strength` ([`KNOBS`]), the largest reach [`MOST`], the knobs as both read them, in
//! f32, `strength` in whole [`STEPS`]ths ([`Occlusion::of`]), and the whole weights of the
//! colour and of black whose mean is the darkened colour ([`Occlusion::weights`]).
use mr_core::{KnobDecl, Knobs};

/// The largest reach.
pub(crate) const MOST: u32 = 4;

/// The steps of `strength`: it is read as a whole number of `1 / STEPS`, so the darkening
/// `1 - strength n / m` is a quotient of whole numbers (`STEPS` m at most
/// [`super::mean::MOST_WEIGHT`]).
pub(crate) const STEPS: u32 = 128;

const _: () = assert!(STEPS * (2 * MOST + 1).pow(2) <= super::mean::MOST_WEIGHT as u32);

/// The knobs of such a darkening.
pub const KNOBS: [KnobDecl; 4] = [
    KnobDecl {
        name: "reach",
        default: 2.0,
        doc: "the window's half side r, 0 to 4 (its whole part, clamped): (2 r + 1)^2 pixels around each pixel",
        modes: &[],
        range: Some((0.0, 4.0)),
    },
    KnobDecl {
        name: "bias",
        default: 0.25,
        doc: "the distance, 0 or more, a neighbour must lie nearer than the pixel to count as an occluder",
        modes: &[],
        range: None,
    },
    KnobDecl {
        name: "range",
        default: 4.0,
        doc: "the distance, above 0, beyond which a nearer neighbour is no occluder: a far-off foreground casts no halo",
        modes: &[],
        range: None,
    },
    KnobDecl {
        name: "strength",
        default: 0.5,
        doc: "0 to 1 (clamped), in whole 128ths (the nearest, ties to even): the darkening when every pixel of the window occludes",
        modes: &[],
        range: Some((0.0, 1.0)),
    },
];

/// The knobs as the darkening reads them.
pub(crate) struct Occlusion {
    /// The window's half side, 0 ..= [`MOST`].
    pub reach: u32,
    /// `bias`, held to 0 or more.
    pub bias: f32,
    pub range: f32,
    /// `strength`, held to 0 ..= 1, in whole [`STEPS`]ths: 0 ..= [`STEPS`].
    pub strength: u32,
}

impl Occlusion {
    /// The knobs `k` as read in f32, as the WGSL reads them; `strength` times [`STEPS`] (exact,
    /// a power of two) rounded to the nearest whole number, ties to even (WGSL's `round`).
    pub fn of(k: &Knobs) -> Occlusion {
        Occlusion {
            reach: super::window::whole(k.get("reach"), 0, MOST),
            bias: (k.get("bias") as f32).max(0.0),
            range: k.get("range") as f32,
            strength: ((k.get("strength") as f32).clamp(0.0, 1.0) * STEPS as f32).round_ties_even() as u32,
        }
    }

    /// The window's number of pixels, (2 reach + 1)^2.
    pub fn size(&self) -> u32 {
        (2 * self.reach + 1).pow(2)
    }

    /// The whole weights of the colour and of black whose mean is the colour darkened by `n`
    /// occluders: `STEPS m - strength n` and `strength n`, of sum `STEPS m`, m = [`Self::size`]
    /// (n below m).
    pub fn weights(&self, n: u32) -> (i32, i32) {
        let dark = (self.strength * n) as i32;
        ((STEPS * self.size()) as i32 - dark, dark)
    }
}
