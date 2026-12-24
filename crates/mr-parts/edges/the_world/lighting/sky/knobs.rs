//! The knobs a lighting technique and its reference both state, written once for both: each
//! set's knobs, defaults and ranges are the same words for the technique and its reference.
use mr_core::KnobDecl;

/// The knobs of occlusion rays.
pub(crate) const OCCLUSION_RAYS: [KnobDecl; 1] = [
    KnobDecl {
        name: "rays",
        default: 4.0,
        doc: "how many occlusion rays per hit (1 to 8, whole)",
        range: Some((1.0, 8.0)),
        kind: mr_core::Numbers::Whole,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of soft shadows: rays towards places across each light's extent.
pub(crate) const SOFT_SHADOWS: [KnobDecl; 1] = [
    KnobDecl {
        name: "rays",
        default: 8.0,
        doc: "how many shadow rays per hit and light towards places across the light's extent, 1 to 16 (whole); a light of no extent takes one",
        range: Some((1.0, 16.0)),
        kind: mr_core::Numbers::Whole,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of a sunlit medium (its density the world's media's).
pub(crate) const SUNLIT_MEDIUM: [KnobDecl; 1] = [
    KnobDecl {
        name: "steps",
        default: 8.0,
        doc: "how many equal parts of the ray send a shadow ray towards the sun, 1 to 32 (whole)",
        range: Some((1.0, 32.0)),
        kind: mr_core::Numbers::Whole,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of bounced rays.
pub(crate) const BOUNCES: [KnobDecl; 1] = [
    KnobDecl {
        name: "seed",
        default: 1.0,
        doc: "which bounces",
        kind: mr_core::Numbers::Whole,
        ..KnobDecl::NONE
    },
];
