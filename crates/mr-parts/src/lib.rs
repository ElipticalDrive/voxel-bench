//! The library of parts: components (`components/<name>/`) and edge types (`edges/<name>/`),
//! each in its own directory and found by `build.rs`. Code outside a part's directory never
//! names it; only the components using an edge type name that type.

include!(concat!(env!("OUT_DIR"), "/parts.rs"));
