//! What worlds of hollow spheres share: the sphere's cells, as plain `(cell, material)` pairs
//! (a world makes its own changes of them). Not a part: no directory.

use crate::edits::Cell;

/// The centre of the sphere, on each axis.
pub(crate) const CENTRE: i32 = 8;

/// A hollow sphere centred on [`CENTRE`]: its outer radius and the cells through it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sphere {
    pub radius: i32,
    pub thickness: i32,
}

impl Sphere {
    /// The cube it fills: its least coordinate on each axis, and its edge.
    pub(crate) fn cube(&self) -> (i32, i32) {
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
