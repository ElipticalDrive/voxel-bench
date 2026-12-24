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
        doc: "the window's half side r, 0 to 4 (whole; held to 4, the window its exact mean is sized for): (2 r + 1)^2 pixels around each pixel",
        range: Some((0.0, 4.0)),
        kind: mr_core::Numbers::Whole,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "bias",
        default: 0.25,
        doc: "the distance, 0 or more, a neighbour must lie nearer than the pixel to count as an occluder",
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "range",
        default: 4.0,
        doc: "the distance, above 0, beyond which a nearer neighbour is no occluder: a far-off foreground casts no halo",
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "strength",
        default: (STEPS / 2) as f64,
        doc: "the darkening when every pixel of the window occludes, in 128ths, 0 to 128 (whole; held to 128, the weights its exact mean is sized for)",
        range: Some((0.0, STEPS as f64)),
        kind: mr_core::Numbers::Whole,
        ..KnobDecl::NONE
    },
];

/// The knobs as the darkening reads them.
pub(crate) struct Occlusion {
    /// The window's half side, 0 ..= [`MOST`].
    pub reach: u32,
    /// `bias`, held to 0 or more.
    pub bias: f32,
    pub range: f32,
    /// `strength`, in whole [`STEPS`]ths, held to 0 ..= [`STEPS`].
    pub strength: u32,
}

impl Occlusion {
    /// The knobs `k` as read in f32, as the WGSL reads them; the whole ones held to the bounds
    /// the exact mean is sized for.
    pub fn of(k: &Knobs) -> Occlusion {
        Occlusion {
            reach: super::window::whole(k.get("reach"), 0, MOST),
            bias: (k.get("bias") as f32).max(0.0),
            range: k.get("range") as f32,
            strength: (k.get("strength") as u32).min(STEPS),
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
