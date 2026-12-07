//! The knobs of a darkening by the nearer pixels of a window, led by each pixel's distance,
//! written once for screen-space ambient occlusion and its reference: `reach`, `bias`, `range`
//! and `strength` ([`KNOBS`]), the largest reach [`MOST`], and the knobs as both read them, in
//! f32 ([`Occlusion::of`]).
use mr_core::{KnobDecl, Knobs};

/// The largest reach.
pub const MOST: u32 = 4;

/// The knobs of such a darkening.
pub const KNOBS: [KnobDecl; 4] = [
    KnobDecl {
        name: "reach",
        default: 2.0,
        doc: "the window's half side r, 0 to 4 (its whole part, clamped): (2 r + 1)^2 pixels around each pixel",
        modes: &[],
    },
    KnobDecl {
        name: "bias",
        default: 0.25,
        doc: "the distance, 0 or more, a neighbour must lie nearer than the pixel to count as an occluder",
        modes: &[],
    },
    KnobDecl {
        name: "range",
        default: 4.0,
        doc: "the distance, above 0, beyond which a nearer neighbour is no occluder: a far-off foreground casts no halo",
        modes: &[],
    },
    KnobDecl {
        name: "strength",
        default: 0.5,
        doc: "0 to 1 (clamped): the darkening when every pixel of the window occludes",
        modes: &[],
    },
];

/// The knobs as the darkening reads them.
pub struct Occlusion {
    /// The window's half side, 0 ..= [`MOST`].
    pub reach: u32,
    /// `bias`, held to 0 or more.
    pub bias: f32,
    pub range: f32,
    /// `strength`, held to 0 ..= 1.
    pub strength: f32,
}

impl Occlusion {
    /// The knobs `k` as read in f32, as the WGSL reads them.
    pub fn of(k: &Knobs) -> Occlusion {
        Occlusion {
            reach: super::window::whole(k.get("reach"), 0, MOST),
            bias: (k.get("bias") as f32).max(0.0),
            range: k.get("range") as f32,
            strength: (k.get("strength") as f32).clamp(0.0, 1.0),
        }
    }

    /// The window's number of pixels, (2 reach + 1)^2.
    pub fn size(&self) -> u32 {
        (2 * self.reach + 1).pow(2)
    }
}
