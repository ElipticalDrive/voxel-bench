//! A world for stress tests: a city of boxes. A ground of `extent` by `extent` cells (y 0, all
//! solid) cut by a street grid: every `block` cells along x and along z a street `street` cells
//! wide, empty from the ground up along its whole length. Each lot between the streets is an
//! open court (a `court` share of them, chosen by `seed`), empty above the ground, or one solid
//! axis-aligned box filling the lot, `low` to `high` cells tall (by `seed`): long clear sight
//! lines down the streets, hard vertical walls, flat roofs.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};

#[cfg(test)]
mod tests;

/// An integer hash.
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// The city's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    block: i32,
    street: i32,
    low: i32,
    high: i32,
    court: f64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let block = (values[1] as i32).clamp(2, extent);
        let street = (values[2] as i32).clamp(1, block - 1);
        let high = (values[4] as i32).clamp(1, extent - 1);
        let low = (values[3] as i32).clamp(1, high);
        let court = if values[5].is_nan() { 0.0 } else { values[5].clamp(0.0, 1.0) };
        Shape { extent, block, street, low, high, court }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// Whether coordinate `a` (along x or z) lies in a street.
    fn street_at(&self, a: i32) -> bool {
        a % self.block < self.street
    }

    /// The lot at column (`x`, `z`) (its index along x and z), if the column is not a street.
    fn lot(&self, x: i32, z: i32) -> Option<(i32, i32)> {
        (!self.street_at(x) && !self.street_at(z)).then_some((x / self.block, z / self.block))
    }

    /// The height of the box on lot (`i`, `j`) under `seed` and its material, or none where
    /// the lot is an open court.
    fn building(&self, (i, j): (i32, i32), seed: u32) -> Option<(i32, u16)> {
        let h = hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ i as u32).wrapping_add(j as u32));
        let court = f64::from(h & 0xffff) / 65536.0 < self.court;
        let height = self.low + (h >> 16) as i32 % (self.high - self.low + 1);
        (!court).then_some((height, 3 + (hash(h) % 3) as u16))
    }

    /// The ground (material 1 under the streets, 2 under the lots), then every building.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let s = self.extent;
        let mut out = vec![];
        for x in 0..s {
            for z in 0..s {
                let lot = self.lot(x, z);
                out.push(Change { cell: [x, 0, z], material: if lot.is_some() { 2 } else { 1 } });
                if let Some((h, material)) = lot.and_then(|l| self.building(l, seed)) {
                    out.extend((1..=h).map(|y| Change { cell: [x, y, z], material }));
                }
            }
        }
        out
    }
}

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the cube of edge `s` from `lo` on each axis, so no cell appears twice.
fn edits(lo: i32, s: i32, n: u32, seed: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let (y, a, b) = (k(f.wrapping_mul(4)) % s, k(f.wrapping_mul(4).wrapping_add(1)) % s, k(f.wrapping_mul(4).wrapping_add(2)) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            Change { cell, material: (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16 }
        })
        .collect()
}

/// The colours of materials 1 to 5 (asphalt, paving, concrete, brick, glass), then grey for
/// every material after them.
const COLOURS: [[f32; 3]; 6] = [[0.3, 0.3, 0.32], [0.55, 0.52, 0.45], [0.7, 0.68, 0.63], [0.7, 0.35, 0.25], [0.35, 0.5, 0.7], [0.7, 0.7, 0.7]];

/// A pale blue sky; full light from above, little from below, less along z than along x.
const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 48.0, "edge of the ground, cells (at least 8)"),
    ("block", 10.0, "cells from one street to the next, the grid's period (2 to extent)"),
    ("street", 3.0, "width of a street, cells (1 to block - 1)"),
    ("low", 4.0, "the lowest a building may be, cells above the ground (1 to high)"),
    ("high", 24.0, "the tallest a building may be, cells above the ground (1 to extent - 1)"),
    ("court", 0.25, "share of the lots left open as courts (0 to 1)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which lots are courts, the buildings' heights and which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole(seed) } else { edits(lo, s, edited, seed, f) };
        f += 1;
        changes.iter().flat_map(|c| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]).collect()
    })
}

/// The colours of its materials, each value.
fn colours(_: &[f64]) -> crate::Feed {
    Box::new(|| {
        let mut out = vec![];
        COLOURS.iter().for_each(|&colour| mr_core::Element::write(&Material { colour }, &mut out));
        out
    })
}

/// Its lights and sky, each value.
fn lights(_: &[f64]) -> crate::Feed {
    Box::new(|| LIGHTS.words())
}

/// The city as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A city of boxes: an extent x extent ground cut by streets street wide every block cells, each lot an open court (a court share) or one solid box low to high tall (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
