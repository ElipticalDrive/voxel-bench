//! The seeded sequence the tests of every crate draw their made inputs from: one linear
//! congruential step, the same numbers per seed on every machine. A crate of its own depending on
//! nothing, so the unit tests of the library take it without linking a second copy of the library.

/// The next number of the sequence `s` holds (its high bits), `s` stepped on.
pub fn next(s: &mut u64) -> u32 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) as u32
}

/// A number in `0..n` (`n` at least 1), drawn from `s`.
pub fn below(s: &mut u64, n: u32) -> u32 {
    next(s) % n
}

/// A number in `[0, 1)` on a grid of 2^-24, drawn from `s`.
pub fn unit(s: &mut u64) -> f32 {
    (next(s) >> 7) as f32 / 16777216.0
}

/// A box on the half-step grid: its low corner in `[-16, 16)`, each side as long as its low
/// coordinate's size modulo 3 (some flat), drawn from `s`.
pub fn made_box(s: &mut u64) -> [[f32; 3]; 2] {
    let lo = [0; 3].map(|_| below(s, 64) as f32 * 0.5 - 16.0);
    [lo, lo.map(|x| x + (x.abs() % 3.0))]
}
