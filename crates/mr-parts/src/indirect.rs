//! Calls of open functions through their values' dynamic form, counted where asked.
//!
//! A provider hands its value of open functions as [`Indirect`]: its edge type's trait object
//! calls through it, and each such call is counted while [`counting`] is on. Code compiled
//! together calls the provider's own value, never this one, so what it calls is not counted.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A provider's value of open functions as its edge type's trait object holds it: each call of
/// the trait through it counted (an edge type implements its trait for it, forwarding).
pub struct Indirect<T>(pub T);

static COUNTING: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);

/// Counts one call through a dynamic form, if counting is on.
#[inline]
pub fn tick() {
    if COUNTING.load(Ordering::Relaxed) {
        CALLS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Turns counting on or off (for the whole process); the count starts again from zero.
pub fn counting(on: bool) {
    CALLS.store(0, Ordering::Relaxed);
    COUNTING.store(on, Ordering::Relaxed);
}

/// Calls counted since [`counting`] last turned it on (by every thread).
pub fn calls() -> u64 {
    CALLS.load(Ordering::Relaxed)
}

/// `value` as its edge type's trait object holds it: in an [`Indirect`], shared.
pub fn shared<T>(value: T) -> std::sync::Arc<Indirect<T>> {
    std::sync::Arc::new(Indirect(value))
}
