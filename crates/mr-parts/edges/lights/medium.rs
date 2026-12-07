//! A uniform medium between the eye and a surface, written once for the shaders seen through
//! one: per channel c, of the surface's colour what the medium leaves, exp(-density_c * t) along
//! the distance t (Beer-Lambert), and of the sky's light what it scatters into the ray, the
//! rest; in Rust ([`through`]) and in WGSL ([`WGSL`], declared by a shader's lights port through
//! [`port`]).
use mr_core::Port;

use mr_core::Vec3;

/// `c` seen through the medium at distance `t` towards `sky`: per channel the sky's share
/// 1 - exp(-density * t), and c + (sky - c) * share, each step an f32 one.
#[inline]
pub fn through(density: Vec3, t: f32, c: Vec3, sky: Vec3) -> Vec3 {
    [0, 1, 2].map(|i| c[i] + (sky[i] - c[i]) * (1.0 - (-density[i] * t).exp()))
}

/// A lights port of a shader seen through a medium: [`super::lit::port`] declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    super::lit::port(name).code("wgsl", WGSL)
}

/// The same as [`through`] in WGSL: `lights_through(c, l, density, t)`, `c` seen through the
/// medium at distance `t` towards the sky of `l`.
pub const WGSL: &str = "
fn lights_through(c: vec3<f32>, l: Lights, density: vec3<f32>, t: f32) -> vec3<f32> {
    let share = vec3<f32>(1.0) - exp(-density * t);
    return c + (vec3<f32>(l.r, l.g, l.b) - c) * share;
}
";
