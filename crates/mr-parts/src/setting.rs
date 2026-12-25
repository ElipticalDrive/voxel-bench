//! A knob declared on one line by its nature: a world's settings, the day. Each states its range,
//! which is no clamp: what a value outside it makes is the declaring part's to say.
use mr_core::{KnobDecl, Mode, Spacing};

/// A whole number walked evenly: a count, or one with 0 for none.
pub(crate) const fn count(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { step: 1.0, ..share(name, default, range, doc) }
}

/// A whole number over orders of magnitude, walked in ratio: an edge, a distance, both ends
/// above 0.
pub(crate) const fn size(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { spacing: Spacing::Logarithmic, ..count(name, default, range, doc) }
}

/// Any number of its range, walked evenly: a share, an angle.
pub(crate) const fn share(name: &'static str, default: f64, range: (f64, f64), doc: &'static str) -> KnobDecl {
    KnobDecl { name, default: Some(default), doc, range: Some(range), ..KnobDecl::NONE }
}

/// Off (0, the default) or on (1).
pub(crate) const fn switch(name: &'static str, doc: &'static str) -> KnobDecl {
    KnobDecl { name, default: Some(0.0), doc, modes: &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }], ..KnobDecl::NONE }
}

/// How many cells a world changes each value after the first (none by default).
pub(crate) const fn edits(doc: &'static str) -> KnobDecl {
    count("edits", 0.0, (0.0, 1024.0), doc)
}

/// Which of a world's random choices: any whole number.
pub(crate) const fn seed(doc: &'static str) -> KnobDecl {
    count("seed", 0.0, (0.0, 255.0), doc)
}
