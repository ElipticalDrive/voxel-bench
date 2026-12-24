//! The knobs of a blur led by each pixel's distance against a distance in focus, written once
//! for depth of field and its reference: `focus`, `range` and `reach` ([`KNOBS`]), the largest
//! reach [`MOST`].
use mr_core::KnobDecl;

/// The largest reach a pixel takes.
pub(crate) const MOST: u32 = 4;

/// The knobs of such a blur.
pub const KNOBS: [KnobDecl; 3] = [
    KnobDecl {
        name: "focus",
        default: 16.0,
        doc: "the distance in focus: a pixel whose hit lies this far away keeps sharp",
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "range",
        default: 8.0,
        doc: "the distance, above 0, over which the blur grows by one pixel of reach: a pixel's reach is the whole part of |distance - focus| / range, at most reach (range 0 or less: every pixel the largest)",
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "reach",
        default: 2.0,
        doc: "the largest reach r, 0 to 4 (whole; held to 4, the window its exact means are sized for): a pixel takes the mean of the (2 r + 1)^2 pixels around it; a miss takes the largest",
        range: Some((0.0, 4.0)),
        kind: mr_core::Numbers::Whole,
        ..KnobDecl::NONE
    },
];
