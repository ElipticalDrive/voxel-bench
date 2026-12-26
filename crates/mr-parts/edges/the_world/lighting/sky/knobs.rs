//! The knobs a lighting technique and its reference both state, written once for both: each
//! set's knobs, defaults and ranges are the same words for the technique and its reference.
use mr_core::KnobDecl;

/// The knobs of occlusion rays.
pub(crate) const OCCLUSION_RAYS: [KnobDecl; 2] = [
    KnobDecl {
        name: "occlusion_rays",
        default: Some(4.0),
        doc: "how many occlusion rays per hit (1 to 8, whole)",
        range: Some((1.0, 8.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "reach",
        default: Some(2.0),
        doc: "how far an occlusion ray goes, in lengths of its direction (a cube's diagonal, sqrt 3)",
        range: Some((0.25, 64.0)),
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of soft shadows: rays towards places across each light's extent.
pub(crate) const SOFT_SHADOWS: [KnobDecl; 1] = [
    KnobDecl {
        name: "rays",
        default: Some(8.0),
        doc: "how many shadow rays per hit and light towards places across the light's extent, 1 to 16 (whole); a light of no extent takes one",
        range: Some((1.0, 16.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of a sunlit medium (its density the world's media's).
pub(crate) const SUNLIT_MEDIUM: [KnobDecl; 1] = [
    KnobDecl {
        name: "steps",
        default: Some(8.0),
        doc: "how many equal parts of the ray ask how much of each light is seen from their middle, 1 to 32 (whole)",
        range: Some((1.0, 32.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];

/// The knobs of bounced rays.
pub(crate) const BOUNCES: [KnobDecl; 2] = [
    KnobDecl {
        name: "seed",
        default: Some(1.0),
        doc: "which bounces",
        step: 1.0,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "reach",
        default: Some(8.0),
        doc: "how far a bounce ray goes, in lengths of its direction (drawn within a cube of half-edge 1)",
        range: Some((1.0, 1024.0)),
        spacing: mr_core::Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
];
