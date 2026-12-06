//! The edits of a world's values after the first, as plain `(cell, material)` pairs (a world makes
//! its own changes of them). Not a part: no directory.

use crate::random::hash;

/// A cell and its material.
pub type Cell = ([i32; 3], u16);

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the cube of edge `s` from `lo` on each axis, so no cell appears twice. Each
/// a `C` (a world's change) made of its cell and material.
pub fn edits<C: From<Cell>>(lo: i32, s: i32, n: u32, seed: u32, f: u32) -> Vec<C> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let (y, a, b) = (k(f.wrapping_mul(4)) % s, k(f.wrapping_mul(4).wrapping_add(1)) % s, k(f.wrapping_mul(4).wrapping_add(2)) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            C::from((cell, (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16))
        })
        .collect()
}
