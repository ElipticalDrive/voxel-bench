//! A world for stress tests: needles on a floor. A cube of `extent` cells with a one-cell floor
//! at its bottom, cut into a grid of squares `cell` cells on a side; the square at column
//! (i, j) holds a needle with the share `density` by a stable hash of (i, j) and `seed`, in a
//! column one cell wide at a place in the square by the hash (never on its last row or column,
//! so no two needles touch), `low` to `high` cells tall by the hash, a different material at its
//! tip. Rays cross many thin objects closely and miss them by a cell: the hard case for
//! empty-space skipping, where each skip is cut short by the next needle.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edits::edits;
use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};
use crate::random::{hash, hash3};

#[cfg(test)]
mod tests;

/// The materials: the floor, a needle's shaft, a needle's tip.
const FLOOR: u16 = 1;
const SHAFT: u16 = 2;
const TIP: u16 = 3;

/// One needle: its cell column and its height (cells above the floor).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Needle {
    column: [i32; 2],
    height: i32,
}

/// The needles' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    cell: i32,
    density: f64,
    low: i32,
    high: i32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let cell = (values[1] as i32).clamp(2, extent);
        let density = if values[2].is_nan() { 0.0 } else { values[2].clamp(0.0, 1.0) };
        let high = (values[4] as i32).clamp(1, extent - 1);
        let low = (values[3] as i32).clamp(1, high);
        Shape { extent, cell, density, low, high }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The squares along each side of the floor.
    fn squares(&self) -> i32 {
        (self.extent + self.cell - 1) / self.cell
    }

    /// Its needles under `seed`: of each square of the grid, those whose hash falls below
    /// `density`, each at a column and a height by the hash, inside the cube.
    fn needles(&self, seed: u32) -> Vec<Needle> {
        let n = self.squares();
        let pick = |h: u32, lo: i32, hi: i32| lo + (h % (hi - lo + 1) as u32) as i32;
        let mut out = vec![];
        for i in 0..n {
            for j in 0..n {
                let h = hash3(seed, i, j, 0x4e11);
                if f64::from(h & 0xffff) / 65536.0 >= self.density {
                    continue;
                }
                let at = |s: i32, h: u32| s * self.cell + pick(h, 0, self.cell - 2);
                let column = [at(i, hash(h)), at(j, hash(hash(h)))];
                if column.iter().all(|&c| c < self.extent) {
                    out.push(Needle { column, height: pick(hash(h ^ 0x7c3b), self.low, self.high) });
                }
            }
        }
        out
    }

    /// The floor, then every needle from the floor up; each cell once.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let e = self.extent;
        let mut out: Vec<Change> = (0..e)
            .flat_map(|x| (0..e).map(move |z| Change { cell: [x, 0, z], material: FLOOR }))
            .collect();
        for n in self.needles(seed) {
            for y in 1..=n.height {
                let material = if y == n.height { TIP } else { SHAFT };
                out.push(Change { cell: [n.column[0], y, n.column[1]], material });
            }
        }
        out
    }
}

/// The colours of materials 1 to 3 (floor, shaft, tip), then grey for every material after
/// them.
const COLOURS: [[f32; 3]; 4] = [[0.35, 0.4, 0.3], [0.6, 0.55, 0.5], [0.85, 0.3, 0.25], [0.7, 0.7, 0.7]];

/// A pale morning sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.7, 0.78, 0.9], sides: [0.9, 0.85, 0.7, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 96.0, "edge of the cube, cells (at least 8)"),
    ("cell", 4.0, "edge of the grid's squares, each holding at most one needle, cells (2 to extent)"),
    ("density", 0.5, "share of the squares holding a needle (0 to 1)"),
    ("low", 8.0, "the least height of a needle, cells (1 to high)"),
    ("high", 40.0, "the greatest height of a needle, cells (1 to extent - 1)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which squares hold a needle, where in them, how tall, and which edits"),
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

/// The needles as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Needles on a floor: thin columns one cell wide, `low` to `high` cells tall, one in each of a `density` share of the grid's squares (`cell` cells a side) by a hash of the square and the seed, a different tip; then `edits` cells a value. Stresses rays passing many thin objects closely, the hard case for empty-space skipping. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
