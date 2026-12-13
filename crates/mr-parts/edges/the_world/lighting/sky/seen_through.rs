//! A uniform medium between the eye and a surface, written once for the shaders seen through
//! one: per channel c, of the surface's colour what the medium leaves, exp(-density_c * t) along
//! the distance t (Beer-Lambert), and of the light scattered into the ray (the sky's, the
//! sun's, as the shader says) the rest; in Rust ([`seen`]) and in WGSL ([`WGSL`], declared by a shader's lights port through
//! [`port`]). And the share of a stretch, 1 - exp(-x), without cancellation ([`share`]). And a
//! medium thinning with height: its optical depth along a ray ([`depth`], in f64 [`depth_exact`]).
use mr_core::Port;

use mr_core::Vec3;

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

/// Colour `c` seen through optical depth `tau` (at least 0) towards `sky`, per channel, without
/// cancellation: below 1/2 c + (sky - c) [`share`](tau), from 1/2 on sky + (c - sky) exp(-tau),
/// the factor always the smaller of the share taken and the part kept (at most 0.61), so a
/// colour or a sky of 0 leaves the other's product within a few steps; each step an f32 one, as
/// [`WGSL`]'s `lights_seen`.
#[inline]
pub fn seen(tau: Vec3, c: Vec3, sky: Vec3) -> Vec3 {
    [0, 1, 2].map(|i| seen_channel(tau[i], c[i], sky[i]))
}

/// One channel of [`seen`].
#[inline]
fn seen_channel(tau: f32, c: f32, sky: f32) -> f32 {
    if tau < 0.5 {
        c + (sky - c) * share(tau)
    } else {
        sky + (c - sky) * (-tau).exp()
    }
}

/// The optical depth, in one colour channel, of a medium of extinction `e` at height `base`,
/// halving over `halving` of height going up (0 or less: even at every height), along the
/// ray from height `y` with the direction's height `dy` (the direction a unit one) between t =
/// `a` and `b`: the integral of e exp(-k (height - base)), k = ln 2 / `halving`, which is
/// e (b - a) exp(-k (y + dy a - base)) (1 - exp(-x)) / x with x = k dy (b - a) (x 0: 1); each
/// factor taken without cancellation ([`share`]); 0 for an extinction of 0 or less. For an
/// even medium bit for bit e (b - a). As [`WGSL`]'s `lights_depth`.
pub fn depth(e: f32, halving: f32, base: f32, y: f32, dy: f32, a: f32, b: f32) -> f32 {
    if e <= 0.0 {
        return 0.0;
    }
    let k = if halving > 0.0 { std::f32::consts::LN_2 / halving } else { 0.0 };
    let (x, at) = (k * (dy * (b - a)), -(k * (y + dy * a - base)));
    let g = if x > 0.0 {
        at.exp() * (share(x) / x)
    } else if x < 0.0 {
        (at - x).exp() * (share(-x) / -x)
    } else {
        at.exp()
    };
    e * (b - a) * g
}

/// [`depth`] in f64, rounded once: the reference's.
pub fn depth_exact(e: f64, halving: f64, base: f64, y: f64, dy: f64, a: f64, b: f64) -> f64 {
    if e <= 0.0 {
        return 0.0;
    }
    let k = if halving > 0.0 { std::f64::consts::LN_2 / halving } else { 0.0 };
    let x = k * dy * (b - a);
    let g = if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x };
    e * (b - a) * (-k * (y + dy * a - base)).exp() * g
}

/// A lights port of a shader seen through a medium: [`super::lit::port`] declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    super::lit::port(name).code("wgsl", WGSL)
}

/// The same as [`share`] in WGSL, `lights_share(x)`; and [`seen`], `lights_seen(c, sky, tau)`,
/// `c` seen through the optical depths `tau` (per channel) towards the in-scattered colour `sky`.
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

fn lights_depth(e: f32, halving: f32, base: f32, y: f32, dy: f32, a: f32, b: f32) -> f32 {
    if (e <= 0.0) { return 0.0; }
    var k = 0.0;
    if (halving > 0.0) { k = 0.6931472 / halving; }
    let x = k * (dy * (b - a));
    let at = -(k * (y + dy * a - base));
    var g = exp(at);
    if (x > 0.0) {
        g = exp(at) * (lights_share(x) / x);
    } else if (x < 0.0) {
        g = exp(at - x) * (lights_share(-x) / -x);
    }
    return e * (b - a) * g;
}

fn lights_seen_channel(c: f32, sky: f32, tau: f32) -> f32 {
    if (tau < 0.5) {
        return c + (sky - c) * lights_share(tau);
    }
    return sky + (c - sky) * exp(-tau);
}

fn lights_seen(c: vec3<f32>, sky: vec3<f32>, tau: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        lights_seen_channel(c.x, sky.x, tau.x),
        lights_seen_channel(c.y, sky.y, tau.y),
        lights_seen_channel(c.z, sky.z, tau.z));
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
            let got = seen([tau; 3], c, sky);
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

    /// [`depth`] against [`depth_exact`] over 100000 made media (extinctions, halvings 0 and
    /// from 0.25 to 16, bases, heights, slopes up and down and level) and spans: within 4 steps
    /// everywhere, and for an even medium bit for bit e (b - a).
    #[test]
    fn depth_within_steps_of_its_integral() {
        let mut s = 5u64;
        let mut r = move || (mr_seeded::next(&mut s) >> 8) as f32 / 16_777_216.0;
        let mut worst = (0, [0.0f32; 7]);
        for i in 0..100_000 {
            let e = r() * 0.5;
            let halving = [0.0, 0.25 + r() * 16.0][i % 2];
            let (base, y) = (r() * 16.0 - 8.0, r() * 16.0 - 8.0);
            let dy = [0.0, r() * 2.0 - 1.0][(i / 2) % 2];
            let a = r() * 8.0;
            let b = a + r() * 64.0;
            let got = depth(e, halving, base, y, dy, a, b);
            if halving == 0.0 {
                assert_eq!(got.to_bits(), (e * (b - a)).to_bits());
            }
            let args = [e, halving, base, y, dy, a, b];
            let [e, h, base, y, dy, a, b] = args.map(f64::from);
            let d = steps(got, depth_exact(e, h, base, y, dy, a, b));
            if d > worst.0 {
                worst = (d, args);
            }
        }
        assert!(worst.0 <= 4, "{worst:?}");
    }
}
