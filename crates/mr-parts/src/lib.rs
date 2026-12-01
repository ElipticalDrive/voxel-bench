//! The library of parts: components (`components/<name>/`), edge types (`edges/<name>/`) and
//! APIs (`apis/<name>/`), each in its own directory and found by `build.rs`. Code outside a
//! part's directory never names it; only the components using an edge type name that type,
//! and components and edge types name the APIs they have code for.

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// A way to steer values of one stored type as a viewpoint (an eye and a point looked at), as
/// a fly window does; edge types offer them (`viewpoints()` in their `mod.rs`), found by type.
#[derive(Clone, Copy)]
pub struct Viewpoint {
    pub ty: std::any::TypeId,
    /// A value of the type, in its stored form, at this eye looking at this target.
    pub words: fn(eye: [f64; 3], target: [f64; 3]) -> Vec<u32>,
    /// The eye and target of a value in its stored form.
    pub of: fn(&[u32]) -> Look,
}

/// An eye and the point it looks at.
pub type Look = ([f64; 3], [f64; 3]);

#[cfg(feature = "planted")]
#[doc(hidden)]
pub mod planted;
