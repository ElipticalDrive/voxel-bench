//! The empty value of a type of open functions.
use super::*;

/// The empty value of a type of open functions, as the type states it from its contract (a
/// query: every ray misses; a volume: no cell): the Rust value native code calls, and per API
/// holding words the code defining the type's functions as those of an output named `value`
/// (`$self.value.NAME`). What a late or asynchronous edge carries in a frame with no value.
#[derive(Clone, Copy, Debug)]
pub struct Empty {
    /// The value native code calls: the empty one.
    pub native: fn() -> Value,
    /// Per API holding words, the code defining the type's functions for it.
    pub code: &'static [(&'static str, &'static str)],
    /// The optional functions of the type ([`TypeFn`]) its code defines, by name; the others
    /// are the type's default.
    pub offers: &'static [&'static str],
}
