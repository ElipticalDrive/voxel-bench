//! The library of parts: components (`components/<name>/`), edge types (`edges/<name>/`) and
//! APIs (`apis/<name>/`), each in its own directory and found by `build.rs`. Code outside a
//! part's directory never names it; only the components using an edge type name that type,
//! and components and edge types name the APIs they have code for.

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

#[cfg(feature = "planted")]
#[doc(hidden)]
pub mod planted;
