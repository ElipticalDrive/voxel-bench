//! The knobs a camera and its reference both state, written once for both.
use mr_core::KnobDecl;

/// The knobs of an orthographic view.
pub const EXTENT: [KnobDecl; 1] = [
    KnobDecl {
        name: "extent",
        default: 32.0,
        doc: "the view's height in cells",
        modes: &[],
        range: None,
    },
];
