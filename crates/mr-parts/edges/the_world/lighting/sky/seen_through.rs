//! The share of the light a stretch of a medium takes away, 1 - exp(-x) of its optical depth x,
//! without cancellation, written once for whatever sees through one, in Rust ([`share`]) and in WGSL
//! ([`WGSL`], declared by a port reading the media). A medium's optical depth along a ray is the
//! world's description's (`crate::edges::the_world::lighting::media::Medium::depth`).

/// The last term of [`share`]'s series: below 1/2 the terms past x^8 / 8! are below 2^-27 of
/// the first.
const TERMS: u32 = 8;

/// 1 - exp(-x) for x >= 0, the share of the light a stretch of optical depth x takes away (and
/// scatters in), without cancellation: below 1/2 its series x (1 - x/2 (1 - x/3 (... (1 -
/// x/8)))) by Horner's rule (every factor between 3/4 and 1, so each step adds about one
/// rounding), from 1/2 on 1 - exp(-x) (exp(-x) at most 0.61, the difference at least 0.39);
/// within a few steps of the true value wherever x is exact: `tests::share_within_steps`.
/// Each step an f32 one, as [`WGSL`]'s `lights_share`.
#[inline]
pub fn share(x: f32) -> f32 {
    if x < 0.5 {
        let mut s = 1.0f32;
        for n in (2..=TERMS).rev() {
            s = 1.0 - x / n as f32 * s;
        }
        x * s
    } else {
        1.0 - (-x).exp()
    }
}

/// The same as [`share`] in WGSL, `lights_share(x)`.
pub const WGSL: &str = "
fn lights_share(x: f32) -> f32 {
    if (x < 0.5) {
        var s = 1.0;
        for (var n = 8u; n >= 2u; n--) {
            s = 1.0 - x / f32(n) * s;
        }
        return x * s;
    }
    return 1.0 - exp(-x);
}
";

#[cfg(test)]
mod tests {
    use super::*;

    /// The steps (f32s in between, by their bits) from `got` to the f64 `want` rounded.
    fn steps(got: f32, want: f64) -> u32 {
        (got.to_bits() as i64 - (want as f32).to_bits() as i64).unsigned_abs() as u32
    }

    /// [`share`] against 1 - exp(-x) in f64 (by `exp_m1`) over 200000 made x from 2^-40 to 60,
    /// the series' side and the other's: within 3 steps everywhere, and 0 at 0.
    #[test]
    fn share_within_steps() {
        assert_eq!(share(0.0).to_bits(), 0);
        let mut s = 7u64;
        let mut worst = (0, 0.0f32);
        for i in 0..200_000 {
            let r = mr_seeded::next(&mut s);
            let x = if i % 2 == 0 {
                (r >> 8) as f32 / 16_777_216.0 * 0.75
            } else {
                f32::from_bits(0x2b80_0000 + r % (0x4270_0000 - 0x2b80_0000))
            };
            let d = steps(share(x), -(-f64::from(x)).exp_m1());
            if d > worst.0 {
                worst = (d, x);
            }
        }
        assert!(worst.0 <= 3, "{worst:?}");
    }
}
