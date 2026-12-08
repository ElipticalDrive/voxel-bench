//! Shading lit by the sun, written once for the shaders of its family: a hit's colour is the
//! material's colour times the light on the face's side times the share of that light reaching
//! the hit (1 where nothing occludes it), plus the material's colour times the sun's strength
//! times n . toward times the share of the sun seen from the hit point, where n . toward is
//! above 0 ([`lit`], [`shade`], each step an f32 one, the last sum the correctly rounded one
//! of `crate::mean`, which no compiler fuses with its products); the same in WGSL
//! ([`shade_wgsl!`], with `crate::mean`'s WGSL),
//! and the share seen by one shadow ray in WGSL ([`shadow_wgsl!`]). The hit point: the ray at
//! the hit's `t` ([`at`]), plus the orientation times [`OFFSET`] ([`point`]). And the places on
//! the sun's disc its rays are cast towards, drawn per pixel ([`place`], [`basis`]).
use mr_core::{Ray, Vec3};

use super::Lights;
use crate::image::Rgb;
use crate::random::hash;

/// How far the hit point is moved off the face, along its orientation.
pub const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
pub const TMAX: f32 = 1000.0;

/// The point `t` along `ray`, each step an f32 one.
#[inline]
pub fn at(ray: &Ray, t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * t)
}

/// The hit point of a hit at `at` oriented `n`: moved off the face by [`OFFSET`].
#[inline]
pub fn point(at: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| at[k] + n[k] * OFFSET)
}

/// The colour of a hit of colour `c` oriented `n`, under lights `l` of which the share `open`
/// of the side's light reaches it (1 where nothing occludes it) and the sun towards `toward` of
/// `strength`: c side open + c strength direct, direct n . toward times the sun's share seen
/// `seen()` (0 to 1), asked only where n . toward is above 0; the two terms summed by
/// `crate::mean::sum`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn lit(c: Vec3, n: [f32; 3], l: &Lights, open: f32, toward: Vec3, strength: Vec3, seen: impl FnOnce() -> f32) -> Rgb {
    let side = l.side(n);
    let d = toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let direct = if facing > 0.0 { facing * seen() } else { 0.0 };
    Rgb([0, 1, 2].map(|k| crate::mean::sum([c[k] * side * open, c[k] * strength[k] * direct])))
}

/// [`lit`] for a hit at `t` along `ray`, unoccluded: the sun's share seen from the hit point
/// `seen(point)`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shade(c: Vec3, n: [f32; 3], t: f32, ray: &Ray, l: &Lights, toward: Vec3, strength: Vec3, seen: impl FnOnce([f32; 3]) -> f32) -> Rgb {
    let origin = point(at(ray, t), n);
    lit(c, n, l, 1.0, toward, strength, || seen(origin))
}

/// The same as [`lit`] per pixel in WGSL, for a node of the family whose input ports are
/// named `$hits` (hits holding their orientation), `$materials`, `$lights`, `$sun` and
/// `$camera`: `fn $self.colour(px, screen, h) -> Rgb`, the sky on a miss, black without
/// materials; the hit point from the camera's ray at the hit's `t`. It calls the node's own
/// `fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32` (the share of the
/// side's light) and `fn $self.seen(px: vec2<u32>, origin: vec3<f32>, d: vec3<f32>) -> f32`
/// (the sun's share seen, asked only where n . d is above 0). It holds `crate::mean`'s WGSL
/// (the two terms summed by `$self.exact_sum2`). With the feature `textures` (pictures on the
/// node's port `pictures`, its hits holding their place) the material's colour is the texel at
/// the place on the side hit by the node's own `$self.texel(m, side, place, c)` (the pictures'
/// shared WGSL, which the node holds inside `$with textures`).
macro_rules! shade_wgsl {
    ($hits:literal, $materials:literal, $lights:literal, $sun:literal, $camera:literal) => {
        concat!(
            crate::mean::exact_wgsl!(),
            "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.", $hits, ") -> Rgb {
    let l = $any.", $lights, "(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.", $materials, ";
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.", $materials, "(min(h.material - 1u, count - 1u));
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let side = lights_side(l, n);
    let s = $any.", $sun, "(0u);
    let d = vec3<f32>(s.dx, s.dy, s.dz);
    let r = $", $camera, ".ray(px, screen);
    let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
    let open = $self.open(px, origin, n);
    let facing = n.x * d.x + n.y * d.y + n.z * d.z;
    var direct = 0.0;
    if (facing > 0.0) { direct = facing * $self.seen(px, origin, d); }
$with textures
    let c = $self.texel(h.material, ray_query_side(n), vec2<f32>(h.u, h.v), vec3<f32>(m.r, m.g, m.b));
    return Rgb($self.exact_sum2(c.x * side * open, c.x * s.r * direct), $self.exact_sum2(c.y * side * open, c.y * s.g * direct), $self.exact_sum2(c.z * side * open, c.z * s.b * direct));
$else
    return Rgb($self.exact_sum2(m.r * side * open, m.r * s.r * direct), $self.exact_sum2(m.g * side * open, m.g * s.g * direct), $self.exact_sum2(m.b * side * open, m.b * s.b * direct));
$end
}
"
        )
    };
}
pub(crate) use shade_wgsl;

/// The sun seen from `origin` by one shadow ray along `d` of the query on the node's port
/// named `$query`, in WGSL: 1 where it meets nothing up to [`TMAX`], else 0;
/// `fn $self.shadow(origin: vec3<f32>, d: vec3<f32>) -> f32`.
macro_rules! shadow_wgsl {
    ($query:literal) => {
        concat!(
            "fn $self.shadow(origin: vec3<f32>, d: vec3<f32>) -> f32 {
    let q = $", $query, ".cast(Ray(origin, d), 1000.0);
    return select(0.0, 1.0, q.material == 0u);
}
"
        )
    };
}
pub(crate) use shadow_wgsl;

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
