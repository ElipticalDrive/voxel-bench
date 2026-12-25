//! A planted reader requiring the optional function `empty` of a volume, over a grid, compiled into
//! the library so that code the scalar API builds can call it (`linked.rs`).
use mr_core::{DynNode, Io};

use super::{Value, VoxelVolume};

/// The boxes a side of the region asked about, the first at its least corner.
pub const SIDE: u32 = 16;

/// The reader's node.
pub struct Boxes;

pub const BOXES: &str = concat!(module_path!(), "::{boxes}");

/// Box `k` of [`SIDE`]³, x fastest, of 4 cells a side, about the origin: `(lo, hi)`.
pub fn of(k: u32) -> ([i32; 3], [i32; 3]) {
    let lo = [k % SIDE, k / SIDE % SIDE, k / (SIDE * SIDE)].map(|v| 4 * (v as i32 - SIDE as i32 / 2));
    (lo, lo.map(|v| v + 4))
}

/// Per index `k`: twice `v`, and 1 more if the volume says box `k` empty.
#[inline]
pub fn boxes<V: VoxelVolume + ?Sized>(_: &Boxes, px: [u32; 2], _: [u32; 2], v: &u32, volume: &V) -> u32 {
    let (lo, hi) = of(px[0]);
    2 * v + volume.empty(lo, hi) as u32
}

impl DynNode for Boxes {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (v, volume): (&Vec<u32>, &Value) = (io.input(1), io.input(2));
        let out: Vec<u32> = io.places().map(|px| boxes(self, px, io.extent, &v[px[0] as usize], &**volume)).collect();
        io.put(0, out);
    }
}
