//! A uniform medium between the eye and a surface, written once for the shaders seen through
//! one: per channel c, of the surface's colour what the medium leaves, exp(-density_c * t) along
//! the distance t (Beer-Lambert), and of the light scattered into the ray (the sky's, the
//! sun's, as the shader says) the rest; in Rust ([`through`]) and in WGSL ([`WGSL`], declared by a shader's lights port through
//! [`port`]). And the share of a stretch, 1 - exp(-x), without cancellation ([`share`]). And a
//! medium thinning with height: its knobs ([`HEIGHT_KNOBS`]) and its optical depth along a ray
//! exactly ([`height_depth`]).
use mr_core::{KnobDecl, Port};

use mr_core::Vec3;

/// `c` seen through the medium at distance `t` towards the in-scattered colour `sky`: per
/// channel the sky's share 1 - exp(-density * t), and c + (sky - c) * share, each step an f32
/// one.
#[inline]
pub fn through(density: Vec3, t: f32, c: Vec3, sky: Vec3) -> Vec3 {
    [0, 1, 2].map(|i| c[i] + (sky[i] - c[i]) * (1.0 - (-density[i] * t).exp()))
}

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

/// Colour `c` seen through optical depth `tau` (at least 0) towards `sky`, without cancellation:
/// below 1/2 c + (sky - c) [`share`](tau), from 1/2 on sky + (c - sky) exp(-tau), the factor
/// always the smaller of the share taken and the part kept (at most 0.61), so a colour or a sky
/// of 0 leaves the other's product within a few steps; each step an f32 one, as [`WGSL`]'s
/// `lights_seen`.
#[inline]
pub fn seen(tau: f32, c: Vec3, sky: Vec3) -> Vec3 {
    if tau < 0.5 {
        let s = share(tau);
        [0, 1, 2].map(|i| c[i] + (sky[i] - c[i]) * s)
    } else {
        let kept = (-tau).exp();
        [0, 1, 2].map(|i| sky[i] + (c[i] - sky[i]) * kept)
    }
}

/// The knobs of a medium thinning with height, density `density` exp(-`falloff` (y - `base`)) at
/// height y counted up from where the ray starts.
pub const HEIGHT_KNOBS: [KnobDecl; 3] = [
    KnobDecl {
        name: "density",
        default: 0.05,
        doc: "how thick the medium is at the height base, per unit of distance (0: none)",
        modes: &[],
        range: Some((0.0, 1.0)),
    },
    KnobDecl {
        name: "base",
        default: -2.0,
        doc: "the height, counted up from where the ray starts, at which the medium is as thick as density",
        modes: &[],
        range: Some((-64.0, 64.0)),
    },
    KnobDecl {
        name: "falloff",
        default: 0.25,
        doc: "how fast the medium thins with height: by e per 1 / falloff of height (0: as thick everywhere)",
        modes: &[],
        range: Some((0.0, 2.0)),
    },
];

/// The optical depth of the medium of [`HEIGHT_KNOBS`] `[density, base, falloff]` along a ray of
/// direction `d` from its start to `t`, in f64: the integral of the density over the ray's
/// length L = t |d|, `density` L exp(`falloff` `base`) (1 - exp(-x)) / x with x = `falloff` t
/// d_y (by `exp_m1`; x 0: 1); 0 for density 0 or less or L 0.
pub fn height_depth(knobs: [f64; 3], t: f64, d: [f64; 3]) -> f64 {
    let [density, base, falloff] = knobs;
    let length = t * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if density <= 0.0 || length == 0.0 {
        return 0.0;
    }
    let x = falloff * t * d[1];
    let g = if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x };
    density * length * (falloff * base).exp() * g
}

/// A lights port of a shader seen through a medium: [`super::lit::port`] declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    super::lit::port(name).code("wgsl", WGSL)
}

/// The same as [`through`] in WGSL: `lights_through(c, sky, density, t)`, `c` seen through the
/// medium at distance `t` towards the in-scattered colour `sky`; and [`share`],
/// `lights_share(x)`; and [`seen`], `lights_seen(c, sky, tau)`.
pub const WGSL: &str = "
fn lights_through(c: vec3<f32>, sky: vec3<f32>, density: vec3<f32>, t: f32) -> vec3<f32> {
    let share = vec3<f32>(1.0) - exp(-density * t);
    return c + (sky - c) * share;
}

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

fn lights_seen(c: vec3<f32>, sky: vec3<f32>, tau: f32) -> vec3<f32> {
    if (tau < 0.5) {
        let s = lights_share(tau);
        return c + (sky - c) * s;
    }
    let kept = exp(-tau);
    return sky + (c - sky) * kept;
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

    /// [`seen`] against c + (sky - c) (1 - exp(-tau)) in f64 (by `exp_m1`, or sky + (c - sky)
    /// exp(-tau) where that is smaller) over 100000 made depths from 2^-40 to 60, colours and
    /// skies of 0 among them: within 6 steps everywhere (share's 3 or exp's, the product and the
    /// sum), however small the result.
    #[test]
    fn seen_within_steps_where_colour_or_sky_is_0() {
        let mut s = 11u64;
        let mut worst = (0, 0.0f32);
        for i in 0..100_000 {
            let r = mr_seeded::next(&mut s);
            let tau = f32::from_bits(0x2b80_0000 + r % (0x4270_0000 - 0x2b80_0000));
            let v = (mr_seeded::next(&mut s) >> 8) as f32 / 16_777_216.0;
            let (a, b) = ([0.0, v, 1.0], [v, 0.0, 0.5]);
            let (c, sky) = if i % 2 == 0 { (a, b) } else { (b, a) };
            let got = seen(tau, c, sky);
            let (share, kept) = (-(-f64::from(tau)).exp_m1(), (-f64::from(tau)).exp());
            for k in 0..3 {
                let (c, sky) = (f64::from(c[k]), f64::from(sky[k]));
                let want =
                    if share < kept { c + (sky - c) * share } else { sky + (c - sky) * kept };
                let d = steps(got[k], want);
                if d > worst.0 {
                    worst = (d, tau);
                }
            }
        }
        assert!(worst.0 <= 6, "{worst:?}");
    }
}
