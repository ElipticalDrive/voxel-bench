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

use mr_core::KnobDecl;

use crate::setting;
use crate::random::hash;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{Coloured},
    the_world::geometry::{self, Edited, Seeded, Change},
};

#[cfg(test)]
mod tests;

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
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let block = (values[1] as i32).clamp(2, extent);
        let street = (values[2] as i32).clamp(1, block - 1);
        let high = (values[4] as i32).clamp(1, extent - 1);
        let low = (values[3] as i32).clamp(1, high);
        let court = if values[5].is_nan() { 0.0 } else { values[5].clamp(0.0, 1.0) };
        Shape { extent, block, street, low, high, court }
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

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }
}

impl Coloured for Shape {
    /// The colours of materials 1 to 5 (asphalt, paving, concrete, brick, glass), then grey for
    /// every material after them.
    const COLOURS: &'static [[f32; 3]] = &[
        [0.3, 0.3, 0.32], [0.55, 0.52, 0.45], [0.7, 0.68, 0.63],
        [0.7, 0.35, 0.25], [0.35, 0.5, 0.7], [0.7, 0.7, 0.7],
    ];
}

impl Lighting for Shape {
    /// A pale blue sky; full light from above, little from below, less along z than along x.
    const LIGHTS: Lights =
        Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("extent", 48.0, (8.0, 512.0), "edge of the ground, cells (at least 8)"),
    setting::size("block", 10.0, (2.0, 128.0), "cells from one street to the next, the grid's period (2 to extent)"),
    setting::size("street", 3.0, (1.0, 64.0), "width of a street, cells (1 to block - 1)"),
    setting::size("low", 4.0, (1.0, 128.0), "the lowest a building may be, cells above the ground (1 to high)"),
    setting::size("high", 24.0, (1.0, 256.0), "the tallest a building may be, cells above the ground (1 to extent - 1)"),
    setting::share("court", 0.25, (0.0, 1.0), "share of the lots left open as courts (0 to 1)"),
    setting::edits("cells changed each value after the first"),
    setting::seed("which lots are courts, the buildings' heights and which edits"),
];

/// The city as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "A city of boxes: an extent x extent ground cut by streets street wide every block cells, each lot an open court (a court share) or one solid box low to high tall (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("extent", 24.0), ("block", 8.0), ("high", 12.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Edited<Shape>>;
}
