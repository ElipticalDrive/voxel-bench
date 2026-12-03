//! Random numbers for the generators of the checks, by one rule: a number of a range is drawn
//! with every bit of its precision random, so it lies on no grid on which the techniques
//! compared could agree by chance (a coarse grid is exact in every precision, and functions of
//! it often are too); and one draw in [`SPECIAL`] is instead a value the generator names special
//! (an end of the range, a value exact in its meaning), so those are met as well.

/// One draw in this many is special.
pub const SPECIAL: u32 = 4;

/// A well mixed word of `x`.
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// Whether the draw of random word `w` is a special one.
pub fn special(w: u32) -> bool {
    w.is_multiple_of(SPECIAL)
}

/// A number in `[lo, hi)` from random word `w`, its 24 bits random (the precision of an `f32`),
/// independent of whether the draw is [`special`].
pub fn uniform(w: u32, lo: f32, hi: f32) -> f32 {
    let unit = (hash(w) >> 8) as f32 / (1u32 << 24) as f32;
    (lo + (hi - lo) * unit).min(hi.next_down())
}

/// A number in `[lo, hi)` from random word `w` ([`uniform`]), or, when the draw is special, one
/// of `special` (none given: never special).
pub fn number(w: u32, lo: f32, hi: f32, specials: &[f32]) -> f32 {
    match specials.len() {
        n if n > 0 && special(w) => specials[(w / SPECIAL) as usize % n],
        _ => uniform(w, lo, hi),
    }
}
