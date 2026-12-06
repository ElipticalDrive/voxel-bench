//! What worlds of hollow spheres share: the sphere's cells and a value's edits, as plain
//! `(cell, material)` pairs (a world makes its own changes of them). Not a part: no directory.

use crate::random::hash;

/// The centre of the sphere, on each axis.
pub const CENTRE: i32 = 8;

/// A hollow sphere centred on [`CENTRE`]: its outer radius and the cells through it.
#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub radius: i32,
    pub thickness: i32,
}

/// A cell and its material.
pub type Cell = ([i32; 3], u16);

impl Sphere {
    /// The cube it fills: its least coordinate on each axis, and its edge.
    pub fn cube(&self) -> (i32, i32) {
        (CENTRE - self.radius, 2 * self.radius + 1)
    }

    /// Whether cell `c` is in the shell: its squared distance from the centre above the inner
    /// radius' square and at most the outer one's.
    pub fn holds(&self, c: [i32; 3]) -> bool {
        let d: i32 = c.iter().map(|a| (a - CENTRE).pow(2)).sum();
        (self.radius - self.thickness).pow(2) < d && d <= self.radius.pow(2)
    }

    /// Every cell of the shell: material 1 below the centre, 5 above.
    pub fn cells(&self) -> Vec<Cell> {
        let (lo, s) = self.cube();
        let mut out = vec![];
        for x in lo..lo + s {
            for y in lo..lo + s {
                for z in (lo..lo + s).filter(|&z| self.holds([x, y, z])) {
                    out.push(([x, y, z], if y < CENTRE { 1 } else { 5 }));
                }
            }
        }
        out
    }
}

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the cube of edge `s` from `lo` on each axis, so no cell appears twice.
pub fn edits(lo: i32, s: i32, n: u32, seed: u32, f: u32) -> Vec<Cell> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let (y, a, b) = (k(f.wrapping_mul(4)) % s, k(f.wrapping_mul(4).wrapping_add(1)) % s, k(f.wrapping_mul(4).wrapping_add(2)) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            (cell, (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16)
        })
        .collect()
}
