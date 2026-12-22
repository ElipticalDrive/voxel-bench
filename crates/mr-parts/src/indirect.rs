//! Calls of open functions through their values' dynamic form, counted where asked.
//!
//! A provider hands its value of open functions as [`Indirect`]: its edge type's trait object
//! calls through it, and each such call is counted in the [`OpenCalls`] of the program that
//! made the value, while that is counting. Code compiled together calls the provider's own
//! value, never this one, so what it calls is not counted.
use mr_core::OpenCalls;
use std::sync::Arc;

/// A provider's value of open functions as its edge type's trait object holds it: each call of
/// the trait through it counted in the second field (an edge type implements its trait for it,
/// forwarding).
pub(crate) struct Indirect<T>(pub T, pub Arc<OpenCalls>);

impl<T> Indirect<T> {
    /// Counts one call through this dynamic form.
    #[inline]
    pub fn tick(&self) {
        self.1.tick();
    }
}

/// `value` as its edge type's trait object holds it: in an [`Indirect`], shared, counting in
/// `calls`.
pub(crate) fn shared<T>(value: T, calls: &Arc<OpenCalls>) -> Arc<Indirect<T>> {
    Arc::new(Indirect(value, calls.clone()))
}
