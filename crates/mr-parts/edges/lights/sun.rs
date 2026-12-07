//! Shading lit by the sun, written once for the shaders of its family: a hit's colour is the
//! material's colour times the light on the face's side, plus the
//! material's colour times the sun's strength times n . toward times the share of the sun seen
//! from the hit point, where n . toward is above 0 ([`shade`], each step an f32 one). The hit
//! point: the camera's ray at the hit's `t`, plus the orientation times [`OFFSET`]. And the
//! places on the sun's disc its rays are cast towards, drawn per pixel ([`place`], [`basis`]).
use mr_core::{Ray, Vec3};

use super::Lights;
use crate::image::Rgb;
use crate::random::hash;

/// How far the hit point is moved off the face, along its orientation.
pub const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
pub const TMAX: f32 = 1000.0;

/// The colour of a hit of colour `c` at `t` along `ray`, oriented `n`, under lights `l` and the
/// sun towards `toward` of `strength`: the sun's share seen from the hit point `seen(point)` (0
/// to 1), asked only where the face looks towards the sun.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shade(c: Vec3, n: [f32; 3], t: f32, ray: &Ray, l: &Lights, toward: Vec3, strength: Vec3, seen: impl FnOnce([f32; 3]) -> f32) -> Rgb {
    let side = l.side(n);
    let d = toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let mut direct = 0.0;
    if facing > 0.0 {
        let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * t + n[k] * OFFSET);
        direct = facing * seen(origin);
    }
    [0, 1, 2].map(|k| c[k] * side + c[k] * strength[k] * direct)
}

/// Half the side of the square of whole numbers a place is drawn from.
pub const HALF: i32 = 2048;
/// How many draws a place takes at most before it is the disc's centre.
pub const TRIES: u32 = 16;

/// Place `i` of pixel `px` on the unit disc, in units of 1 / [`HALF`]: whole numbers `(a, b)`
/// drawn from 12 bits each of a hashed word, `a` from the low ones, in `-HALF..HALF`, drawn
/// again from the word hashed until a^2 + b^2 < HALF^2, at most [`TRIES`] times (then `(0, 0)`).
/// Integers only, so every API draws the same places.
pub fn place(px: [u32; 2], i: u32) -> [i32; 2] {
    let mut w = hash(px[0] ^ hash(px[1] ^ hash(i)));
    for _ in 0..TRIES {
        let a = (w & 0xfff) as i32 - HALF;
        let b = (w >> 12 & 0xfff) as i32 - HALF;
        if a * a + b * b < HALF * HALF {
            return [a, b];
        }
        w = hash(w);
    }
    [0, 0]
}

/// The same as [`place`] in WGSL: `fn $self.place(px: vec2<u32>, i: u32) -> vec2<i32>`, calling
/// `$self.hash` ([`crate::random::hash_wgsl!`]).
macro_rules! place_wgsl {
    () => {
        "
fn $self.place(px: vec2<u32>, i: u32) -> vec2<i32> {
    var w = $self.hash(px.x ^ $self.hash(px.y ^ $self.hash(i)));
    for (var k = 0u; k < 16u; k++) {
        let a = i32(w & 0xfffu) - 2048;
        let b = i32((w >> 12u) & 0xfffu) - 2048;
        if (a * a + b * b < 2048 * 2048) { return vec2<i32>(a, b); }
        w = $self.hash(w);
    }
    return vec2<i32>(0, 0);
}
"
    };
}
pub(crate) use place_wgsl;

/// Two unit vectors across unit vector `d` and each other (Duff et al., 2017): with s = 1 where
/// d's z is at least 0, else -1, a = -1 / (s + z) and b = x y a, u = (1 + s x^2 a, s b, -s x)
/// and v = (b, s + y^2 a, -y), each step an f32 one in that order.
pub fn basis(d: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let [x, y, z] = d;
    let s = if z >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (s + z);
    let b = x * y * a;
    ([1.0 + s * x * x * a, s * b, -s * x], [b, s + y * y * a, -y])
}
