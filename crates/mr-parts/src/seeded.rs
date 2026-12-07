//! The seeded sequence the components' unit tests draw their made inputs from: one linear
//! congruential step, the same numbers per seed on every machine.

/// The next number of the sequence `s` holds (its high bits), `s` stepped on.
pub fn next(s: &mut u64) -> u32 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) as u32
}
