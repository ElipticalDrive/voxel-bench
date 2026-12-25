//! Random numbers for the generators of the checks, by one rule: a number of a range is drawn
//! with every bit of its precision random, so it lies on no grid on which the techniques
//! compared could agree by chance (a coarse grid is exact in every precision, and functions of
//! it often are too); and one draw in [`SPECIAL`] is instead a value the generator names special
//! (an end of the range, a value exact in its meaning), so those are met as well.

/// One draw in this many is special.
pub(crate) const SPECIAL: u32 = 4;

use mr_core::Ray;

/// A well mixed word of `x`.
pub(crate) fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// A well mixed word of a seed and a cell `(a, b, c)`.
pub(crate) fn hash3(seed: u32, a: i32, b: i32, c: i32) -> u32 {
    hash(hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ a as u32).wrapping_add(b as u32)) ^ c as u32)
}

/// The WGSL of [`hash`] and [`hash3`], word for word the same: `fn $self.hash(x: u32) -> u32`
/// and `fn $self.hash3(seed: u32, a: i32, b: i32, c: i32) -> u32` (WGSL's u32 products wrap).
macro_rules! hash_wgsl {
    () => {
        "fn $self.hash(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn $self.hash3(seed: u32, a: i32, b: i32, c: i32) -> u32 {
    return $self.hash($self.hash($self.hash((seed * 0x9e3779b9u) ^ u32(a)) + u32(b)) ^ u32(c));
}
"
    };
}
pub(crate) use hash_wgsl;

/// The word of frame `frame` of a generator of seed `seed`, from which its numbers of that frame
/// are drawn.
pub(crate) fn of_frame(seed: u32, frame: u32) -> u32 {
    hash(hash(seed) ^ frame.wrapping_mul(0x9e37_79b9))
}

/// A number in `[0, 1)` from the upper 24 bits of `w` (the precision of an `f32`).
pub fn unit(w: u32) -> f32 {
    (w >> 8) as f32 / (1u32 << 24) as f32
}

/// A point of the unit sphere from two numbers `u`, `v` in `[0, 1)`: its height `2u - 1`, its
/// angle about the vertical `2 pi v`.
pub fn direction(u: f32, v: f32) -> [f32; 3] {
    let (z, phi) = (2.0 * u - 1.0, std::f32::consts::TAU * v);
    let ring = (1.0 - z * z).max(0.0).sqrt();
    [ring * phi.cos(), z, ring * phi.sin()]
}

/// A random eye and target of the frame's word `s` (its draws `s ^ 0` to `s ^ 5`): the eye
/// between a fifth of `distance` and `distance` cells from the origin, the target within 4 cells
/// of the origin along each axis.
pub(crate) fn eye_and_target(s: u32, distance: f32) -> [[f32; 3]; 2] {
    let r = |i: u32| unit(hash(s ^ i));
    let far = distance * (0.2 + 0.8 * r(2));
    [direction(r(0), r(1)).map(|c| c * far), [3, 4, 5].map(|i| 8.0 * r(i) - 4.0)]
}

/// The slot of a table of `room` slots (a power of two) at which to start looking for cell `c`.
pub(crate) fn first_slot(c: [i32; 3], room: usize) -> usize {
    let h = (c[0] as u32).wrapping_mul(73856093) ^ (c[1] as u32).wrapping_mul(19349663) ^ (c[2] as u32).wrapping_mul(83492791);
    h as usize & (room - 1)
}

/// The WGSL of [`first_slot`]'s word before it is cut to the table: `fn $self.cell_hash(c:
/// vec3<i32>) -> u32`.
macro_rules! cell_hash_wgsl {
    () => {
        "fn $self.cell_hash(c: vec3<i32>) -> u32 {
    let u = bitcast<vec3<u32>>(c);
    return (u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u);
}
"
    };
}
pub(crate) use cell_hash_wgsl;

/// Whether the draw of random word `w` is a special one.
pub(crate) fn special(w: u32) -> bool {
    w.is_multiple_of(SPECIAL)
}

/// A number in `[lo, hi)` from random word `w`, its 24 bits random (the precision of an `f32`),
/// independent of whether the draw is [`special`].
pub(crate) fn uniform(w: u32, lo: f32, hi: f32) -> f32 {
    (lo + (hi - lo) * unit(hash(w))).min(hi.next_down())
}

/// A number in `[lo, hi)` from random word `w` ([`uniform`]), or, when the draw is special, one
/// of `special` (none given: never special).
pub fn number(w: u32, lo: f32, hi: f32, specials: &[f32]) -> f32 {
    match specials.len() {
        n if n > 0 && special(w) => specials[(w / SPECIAL) as usize % n],
        _ => uniform(w, lo, hi),
    }
}

/// A number in `[-range, range)` from random word `w`, made without rounding: a whole number of
/// as many bits as fit in an `f32` (24) times a power of two, the finest whose multiples reach
/// `range`. So code of every API makes the same number, also where it fuses a product into a
/// sum (which only rounding could tell apart), and its exact value is known.
pub fn exact(w: u32, range: u32) -> f32 {
    let (whole, step) = exact_grid(range);
    ((hash(w) % (2 * whole)) as i32 - whole as i32) as f32 * step
}

/// [`exact`] in WGSL: `fn $self.exact(w: u32, range: u32) -> f32`, calling `$self.hash`
/// ([`hash_wgsl!`]).
macro_rules! exact_wgsl {
    () => {
        "// random::exact: a whole number of up to 24 bits times 2^-m, no rounding.
fn $self.exact(w: u32, range: u32) -> f32 {
    let m = 23u - (firstLeadingBit(max(range, 1u) - 1u) + 1u);
    let whole = max(range, 1u) << m;
    return f32(i32($self.hash(w) % (2u * whole)) - i32(whole)) * bitcast<f32>((127u - m) << 23u);
}
"
    };
}
pub(crate) use exact_wgsl;

/// Point `i` of seed `seed` as a probe of what is found at surfaces asks it: a point of the box of
/// `range` cells each side of the origin ([`exact`]), moved onto a side of the cell it lies in and
/// 1/1024 off it, and that side's orientation (across a drawn axis, to its lower or upper end);
/// one in eight as drawn, with no orientation. No step rounds for a `range` up to 4096.
pub fn off_a_face(i: u32, seed: u32, range: u32) -> ([f32; 3], [f32; 3]) {
    let s = hash(seed);
    let r = |k: u32| hash(s ^ (4 * i + k));
    let (mut p, mut n) = ([0, 1, 2].map(|a| exact(r(a), range)), [0.0; 3]);
    let side = r(3);
    if !(side / 6).is_multiple_of(8) {
        let (a, up) = ((side % 3) as usize, side / 3 % 2 == 1);
        n[a] = if up { 1.0 } else { -1.0 };
        p[a] = p[a].floor() + n[a] * (1.0 / 1024.0);
    }
    (p, n)
}

/// [`off_a_face`] in WGSL: `fn $self.off_a_face(i: u32, seed: u32, range: u32) -> mat2x3<f32>` (the
/// point, then the orientation), calling `$self.hash` and `$self.exact` ([`hash_wgsl!`],
/// [`exact_wgsl!`]).
macro_rules! off_a_face_wgsl {
    () => {
        "fn $self.off_a_face(i: u32, seed: u32, range: u32) -> mat2x3<f32> {
    let s = $self.hash(seed);
    var p = vec3<f32>($self.exact($self.hash(s ^ (4u * i)), range), $self.exact($self.hash(s ^ (4u * i + 1u)), range), $self.exact($self.hash(s ^ (4u * i + 2u)), range));
    var n = vec3<f32>(0.0);
    let side = $self.hash(s ^ (4u * i + 3u));
    if ((side / 6u) % 8u != 0u) {
        let a = side % 3u;
        n[a] = select(-1.0, 1.0, (side / 3u) % 2u == 1u);
        p[a] = floor(p[a]) + n[a] * (1.0 / 1024.0);
    }
    return mat2x3<f32>(p, n);
}
"
    };
}
pub(crate) use off_a_face_wgsl;

/// [`exact`]'s grid for `range` (at most 2^23): how many steps reach `range`, and the step, `2^-m` with `m` the
/// largest that keeps twice the steps within 24 bits (as WGSL computes it: `m = 23 -
/// (firstLeadingBit(range - 1) + 1)`, 23 for a range of 1).
fn exact_grid(range: u32) -> (u32, f32) {
    let range = range.max(1);
    let m = 23 - (32 - (range - 1).leading_zeros());
    (range << m, f32::from_bits((127 - m) << 23))
}

/// Ray `i` of seed `seed` and its `tmax`, as a probe of ray queries asks it: from and towards
/// points of the box of `range` cells each side of the origin, each coordinate [`exact`], or, a
/// special ray, on a grid of 1/64 of a cell; one in eight with a direction component zero, one in
/// four with a short `tmax` (else 1000); `aim`: made to meet cells where they touch (starting on a
/// face, through an edge or a corner, or along a face, a quarter each; coordinates floored).
pub fn ray(i: u32, seed: u32, range: u32, aim: bool) -> (Ray, f32) {
    let s = hash(seed);
    let r = |k: u32| hash(s ^ (16 * i + k));
    let grid = special(r(8));
    let number = |w: u32| if grid { (w % (128 * range)) as f32 * (1.0 / 64.0) - range as f32 } else { exact(w, range) };
    let point = |k: u32| [0, 1, 2].map(|a| number(r(k + a)));
    let (mut origin, mut target) = (point(0), point(3));
    if aim {
        let c = hash(r(6) ^ 0x51ed_270b);
        let (a, b) = ((c / 4 % 3) as usize, ((c / 4 + 1) % 3) as usize);
        match c % 4 {
            0 => origin[a] = origin[a].floor(),
            1 => (target[a], target[b]) = (target[a].floor(), target[b].floor()),
            2 => (origin[a], target[a]) = (origin[a].floor(), origin[a].floor()),
            _ => target = target.map(f32::floor),
        }
    }
    let mut dir = [0, 1, 2].map(|a| target[a] - origin[a]);
    let pick = r(6);
    if pick.is_multiple_of(8) {
        dir[(pick / 8 % 3) as usize] = 0.0;
    }
    if dir == [0.0; 3] {
        dir[1] = 1.0;
    }
    let p = r(7);
    let tmax = if !p.is_multiple_of(4) {
        1000.0
    } else if grid {
        (p / 4 % (64 * range)) as f32 * (1.0 / 64.0)
    } else {
        exact(r(9), range).abs()
    };
    (Ray { origin, dir }, tmax)
}

/// An end of what a touching ray may meet (`0 <= t <= tmax`), asked of ray `i` of seed `seed`.
enum End {
    /// Up to exactly the `t` it meets something at.
    Last,
    /// From exactly where this ray, along an axis, meets something, on that axis (the index).
    First(Ray, usize),
}

/// The end ray `i` of seed `seed` is asked at: one in four the last, one in four the first, along
/// a random axis from a point of the box of `range` cells each side of the origin, off any grid
/// (so it meets faces, not edges).
fn end(i: u32, seed: u32, range: u32) -> Option<End> {
    let s = hash(seed);
    let r = |k: u32| hash(s ^ (16 * i + k));
    let e = r(10);
    match e % 4 {
        0 => Some(End::Last),
        1 => {
            let (a, mut dir) = ((e / 4 % 3) as usize, [0.0; 3]);
            dir[a] = if (e / 12).is_multiple_of(2) { 1.0 } else { -1.0 };
            Some(End::First(Ray { origin: [11, 12, 13].map(|k| exact(r(k), range)), dir }, a))
        }
        _ => None,
    }
}

/// The ray `i` of seed `seed`, drawn as `ray` up to `tmax`, moved to the end it is asked at
/// ([`end`]), by where `meets` (the `t` a query itself gives along a ray, of any length) says
/// something is: so the end is the query's own number to the bit. As drawn where nothing is met. A
/// start is taken to the nearest 1/1024 on the axis it was found along, which undoes the rounding
/// of `t` for a face on that grid; its other coordinates are the drawn ones.
pub(crate) fn at_an_end(
    i: u32,
    seed: u32,
    range: u32,
    (mut ray, mut tmax): (Ray, f32),
    meets: impl Fn(&Ray) -> Option<f32>,
) -> (Ray, f32) {
    match end(i, seed, range) {
        Some(End::Last) => tmax = meets(&ray).unwrap_or(tmax),
        Some(End::First(along, a)) => {
            if let Some(t) = meets(&along) {
                ray.origin = along.origin;
                ray.origin[a] = ((along.origin[a] + along.dir[a] * t) * 1024.0).round_ties_even() * (1.0 / 1024.0);
            }
        }
        None => {}
    }
    (ray, tmax)
}
