//! Arithmetic a reference writes once and works twice: in f32, each operation one correctly
//! rounded step (the contract a component is held to), and in f64, rounded to f32 once at the
//! end (the truth it approximates, [`mr_core::Port::truth_of`]). A reference writes its formula
//! over [`Real`] and calls it at both.

use std::ops::{Add, Div, Mul, Neg, Sub};

/// A number of either width: the operations a reference's formula uses.
pub trait Real: Copy + PartialOrd + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self> {
    /// The constant or knob `x` at this width (an f32 correctly rounded from it).
    fn of(x: f64) -> Self;
    /// The value at f32, rounded once.
    fn f32(self) -> f32;
    /// The value at f64 (exact).
    fn f64(self) -> f64;
    /// The larger, as f32::max.
    fn max(self, other: Self) -> Self;
    /// The smaller, as f32::min.
    fn min(self, other: Self) -> Self;
    /// The magnitude.
    fn abs(self) -> Self;
}

macro_rules! real {
    ($t:ty) => {
        impl Real for $t {
            fn of(x: f64) -> Self {
                x as $t
            }
            fn f32(self) -> f32 {
                self as f32
            }
            fn f64(self) -> f64 {
                self as f64
            }
            fn max(self, other: Self) -> Self {
                <$t>::max(self, other)
            }
            fn min(self, other: Self) -> Self {
                <$t>::min(self, other)
            }
            fn abs(self) -> Self {
                <$t>::abs(self)
            }
        }
    };
}
real!(f32);
real!(f64);
