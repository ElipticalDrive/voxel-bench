//! Shading lit by the world's lights, written once for the shaders of its family: a hit's
//! colour is the material's colour times the sky's light on the face's side times the share of
//! that light reaching the hit (1 where nothing occludes it), plus per light of the list the
//! material's colour times the light's strength at the hit point times n . d times the share of
//! the light seen from there, where n . d is above 0 (d the direction toward the light: the
//! functions of `lights`); each step an f32 one, the terms summed exactly and rounded once by
//! `crate::mean::Exact`, so in any order and with no compiler fusing a product into the sum
//! ([`lit`], [`shade`]); the same in WGSL ([`shade_wgsl!`], with `crate::mean`'s WGSL), and a
//! light's share seen by one shadow ray in WGSL ([`shadow_wgsl!`]). The hit point: the ray at
//! the hit's `t` ([`at`]), plus the orientation times [`OFFSET`] ([`point`]). And the places on
//! a light's extent its rays are cast towards, drawn per pixel ([`place`]).
use mr_core::{Ray, Vec3};

use super::Lights;
use crate::edges::the_world::lighting::lights::{self, Light};
use crate::image::Rgb;
use crate::random::hash;

/// How far the hit point is moved off the face, along its orientation.
pub(crate) const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray towards a direction light goes.
#[cfg(test)]
pub(crate) const TMAX: f32 = lights::FAR;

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

/// The colour of a hit of colour `c` oriented `n` at point `p`, under the sky's light `l` of
/// which the share `open` of the side's light reaches it (1 where nothing occludes it) and
/// `lights`: c side open plus, per light, c times its [`lights::strength`] at `p` times
/// n . d times its share seen `seen(light, d)` (0 to 1), d its [`lights::toward`] from `p`,
/// asked only where n . d is above 0; all terms summed exactly and rounded once
/// ([`crate::mean::Exact`]: in any order, so a light facing away adds nothing).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn lit(c: Vec3, n: [f32; 3], l: &Lights, open: f32, list: &[Light], p: [f32; 3], mut seen: impl FnMut(&Light, Vec3) -> f32) -> Rgb {
    let side = l.side(n);
    let mut sums = [crate::mean::Exact::default(); 3];
    (0..3).for_each(|k| sums[k].add(c[k] * side * open, 1));
    for light in list {
        let d = lights::toward(light, p);
        let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
        if facing > 0.0 {
            let direct = facing * seen(light, d);
            let s = lights::strength(light, p);
            (0..3).for_each(|k| sums[k].add(c[k] * s[k] * direct, 1));
        }
    }
    Rgb(sums.map(|e| e.sum()))
}

/// [`lit`] for a hit at `t` along `ray`, unoccluded, from its hit point: a light's share seen
/// `seen(point, light, d)`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shade(c: Vec3, n: [f32; 3], t: f32, ray: &Ray, l: &Lights, list: &[Light], mut seen: impl FnMut([f32; 3], &Light, Vec3) -> f32) -> Rgb {
    let origin = point(at(ray, t), n);
    lit(c, n, l, 1.0, list, origin, |light, d| seen(origin, light, d))
}

/// The same as [`lit`] per pixel in WGSL, for a node of the family whose input ports are
/// named `$hits` (hits holding their orientation), `$materials`, `$sky` (the sky's light),
/// `$lights` (the list of lights, declaring `lights::WGSL`) and `$camera`:
/// `fn $self.shaded(px, screen, h) -> Rgb`, the sky on a miss, black without materials, and
/// `fn $self.colour(px, screen, h) -> Rgb`, the
/// hit point from the camera's ray at the hit's `t`. It calls the node's own
/// `fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32` (the share of the
/// side's light) and
/// `fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32` (a light's
/// share seen, asked only where n . d is above 0). It holds `crate::mean`'s WGSL (the terms
/// summed by `$self.exact_add`, `$self.exact_sum`). With the feature `textures` (pictures on
/// the node's port `pictures`, its hits holding their place) the material's colour is the
/// texel at the place on the side hit by the node's own `$self.texel(m, side, place, c)` (the
/// pictures' shared WGSL, which the node holds inside `$with textures`).
macro_rules! shade_wgsl {
    ($hits:literal, $materials:literal, $sky:literal, $lights:literal, $camera:literal) => {
        concat!(
            crate::mean::exact_wgsl!(),
            "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.", $hits, ") -> Rgb {
    let c = $self.shaded(px, screen, h);
    return c;
}

fn $self.shaded(px: vec2<u32>, screen: vec2<u32>, h: $type.", $hits, ") -> Rgb {
    let l = $any.", $sky, "(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.", $materials, ";
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.", $materials, "(min(h.material - 1u, count - 1u));
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let side = lights_side(l, n);
    let r = $", $camera, ".ray(px, screen);
    let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
    let open = $self.open(px, origin, n);
$with textures
    let c = $self.texel(h.material, ray_query_side(n), vec2<f32>(h.u, h.v), vec3<f32>(m.r, m.g, m.b));
$else
    let c = vec3<f32>(m.r, m.g, m.b);
$end
    // Each light's share seen cast once and kept (the first 8; any further one cast again per
    // channel), then one channel after another: three exact sums live at once came out 1-2
    // steps high on some pixels on the GPU (NVIDIA, as pointers or by value; the CPU equal).
    let lit = $count.", $lights, ";
    var direct: array<f32, 8>;
    for (var i = 0u; i < min(lit, 8u); i++) {
        direct[i] = $self.direct(px, origin, n, $any.", $lights, "(i));
    }
    var out = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        var e: array<i32, 21>;
        $self.exact_add(&e, c[k] * side * open, 1);
        for (var i = 0u; i < lit; i++) {
            let li = $any.", $lights, "(i);
            var share: f32;
            if (i < 8u) { share = direct[i]; } else { share = $self.direct(px, origin, n, li); }
            if (share != 0.0) {
                $self.exact_add(&e, c[k] * light_strength(li, origin)[k] * share, 1);
            }
        }
        out[k] = $self.exact_sum(&e);
    }
    return Rgb(out.x, out.y, out.z);
}

// n . d times the light's share seen from origin, 0 where n . d is not above 0.
fn $self.direct(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>, li: Light) -> f32 {
    let d = light_toward(li, origin);
    let facing = n.x * d.x + n.y * d.y + n.z * d.z;
    if (facing > 0.0) { return facing * $self.seen(px, origin, li, d); }
    return 0.0;
}
"
        )
    };
}
pub(crate) use shade_wgsl;

/// A light's share seen from `origin` by one shadow ray along `d` of the query on the node's
/// port named `$query`, in WGSL: 1 where it meets nothing up to the light's reach, else 0;
/// `fn $self.shadow(origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32`.
macro_rules! shadow_wgsl {
    ($query:literal) => {
        concat!(
            "fn $self.shadow(origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 {
    let q = $", $query, ".cast(Ray(origin, d), light_reach(l, origin));
    return select(0.0, 1.0, q.material == 0u);
}
"
        )
    };
}
pub(crate) use shadow_wgsl;

/// Half the side of the square of whole numbers a place is drawn from.
pub(crate) const HALF: i32 = 2048;
/// How many draws a place takes at most before it is the disc's centre.
const TRIES: u32 = 16;

/// The word place `i` of pixel `px` is drawn from first.
fn word(px: [u32; 2], i: u32) -> u32 {
    hash(px[0] ^ hash(px[1] ^ hash(i)))
}

/// Whole numbers `(a, b)` drawn from 12 bits each of `w`, `a` from the low ones, in
/// `-HALF..HALF`.
fn drawn(w: u32) -> [i32; 2] {
    [(w & 0xfff) as i32 - HALF, (w >> 12 & 0xfff) as i32 - HALF]
}

/// Place `i` of pixel `px` on the unit disc, in units of 1 / [`HALF`]: whole numbers `(a, b)`
/// drawn from 12 bits each of a hashed word, `a` from the low ones, in `-HALF..HALF`, drawn
/// again from the word hashed until a^2 + b^2 < HALF^2, at most [`TRIES`] times (then `(0, 0)`).
/// Integers only, so every API draws the same places.
pub fn place(px: [u32; 2], i: u32) -> [i32; 2] {
    let mut w = word(px, i);
    for _ in 0..TRIES {
        let [a, b] = drawn(w);
        if a * a + b * b < HALF * HALF {
            return [a, b];
        }
        w = hash(w);
    }
    [0, 0]
}

/// Place `i` of pixel `px` on the square from -1 to 1, in units of 1 / [`HALF`]: the first
/// whole numbers [`place`] draws, kept wherever they lie.
pub(crate) fn square(px: [u32; 2], i: u32) -> [i32; 2] {
    drawn(word(px, i))
}

/// The same as `lights::Shape::place` in WGSL, `shape` as `light_shape` gives it (0 the point,
/// 1 the disc: [`place`], 2 the square: [`square`]): `fn $self.place(px: vec2<u32>, i: u32,
/// shape: u32) -> vec2<i32>`, calling `$self.hash` ([`crate::random::hash_wgsl!`]).
macro_rules! place_wgsl {
    () => {
        "
fn $self.place(px: vec2<u32>, i: u32, shape: u32) -> vec2<i32> {
    if (shape == 0u) { return vec2<i32>(0, 0); }
    var w = $self.hash(px.x ^ $self.hash(px.y ^ $self.hash(i)));
    for (var k = 0u; k < 16u; k++) {
        let a = i32(w & 0xfffu) - 2048;
        let b = i32((w >> 12u) & 0xfffu) - 2048;
        if (shape == 2u || a * a + b * b < 2048 * 2048) { return vec2<i32>(a, b); }
        w = $self.hash(w);
    }
    return vec2<i32>(0, 0);
}
"
    };
}
pub(crate) use place_wgsl;
