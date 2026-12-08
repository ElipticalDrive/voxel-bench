//! The knobs a lighting technique and its reference both state, written once for both: each
//! set's knobs, defaults and ranges are the same words for the technique and its reference.
use mr_core::KnobDecl;

/// The knobs of occlusion rays.
pub const OCCLUSION_RAYS: [KnobDecl; 1] = [
    KnobDecl {
        name: "rays",
        default: 4.0,
        doc: "how many occlusion rays per hit (1 to 8)",
        modes: &[],
        range: Some((1.0, 8.0)),
    },
];

/// The knobs of shadows of a sun disc.
pub const SUN_DISC: [KnobDecl; 2] = [
    KnobDecl {
        name: "radius",
        default: 0.0625,
        doc: "the sun disc's radius at distance 1 across its direction, 0 to 1 (its angular radius atan of it); 0 one ray, the hard shadow",
        modes: &[],
        range: Some((0.0, 1.0)),
    },
    KnobDecl {
        name: "rays",
        default: 8.0,
        doc: "how many shadow rays per hit towards places on the disc, 1 to 16 (whole)",
        modes: &[],
        range: Some((1.0, 16.0)),
    },
];

/// The knobs of a sunlit medium.
pub const SUNLIT_MEDIUM: [KnobDecl; 2] = [
    KnobDecl {
        name: "density",
        default: 0.02,
        doc: "how thick the medium is, per unit of distance along the ray (0: none, the surface as one shadow ray shows it)",
        modes: &[],
        range: None,
    },
    KnobDecl {
        name: "steps",
        default: 8.0,
        doc: "how many equal parts of the ray send a shadow ray towards the sun, 1 to 32 (whole)",
        modes: &[],
        range: Some((1.0, 32.0)),
    },
];

/// The knobs of bounced rays.
pub const BOUNCES: [KnobDecl; 1] = [
    KnobDecl {
        name: "seed",
        default: 1.0,
        doc: "which bounces",
        modes: &[],
        range: None,
    },
];
