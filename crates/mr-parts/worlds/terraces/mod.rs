//! A world for stress tests: terraced terrain, a heightfield. A ground of `extent` by `extent`
//! cells whose columns are each solid from the floor up to their height and empty above: rolling
//! hills (a seeded smooth value noise, `relief` cells from lowest to highest) cut into terraces
//! `step` cells high, a `flat` share of each step level (the low ones flat basins), the rest a
//! slope up to the next. No holes, no overhang: the best case for heightfield and column walks,
//! the opposite of the lattice and of the far field.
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

/// The terrain's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    relief: i32,
    flat: f64,
    step: i32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let relief = (values[1] as i32).clamp(1, extent - 1);
        let flat = if values[2].is_nan() { 0.0 } else { values[2].clamp(0.0, 1.0) };
        Shape { extent, relief, flat, step: (values[3] as i32).clamp(1, relief) }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The hills before the terraces at column (`x`, `z`) under `seed`, 0 to 1: two octaves of
    /// value noise (lattice values by hash, blended by smoothstep), the coarse one a third of
    /// `extent` across, the fine one half of it at half the weight.
    fn hills(&self, x: i32, z: i32, seed: u32) -> f64 {
        let octave = |cells: f64, salt: u32| {
            let (u, v) = ((f64::from(x) + 0.5) / cells, (f64::from(z) + 0.5) / cells);
            let (i, j) = (u.floor(), v.floor());
            let at = |a: f64, b: f64| {
                let h = hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ salt ^ a as u32).wrapping_add(b as u32));
                f64::from(h & 0xffff) / 65535.0
            };
            let s = |t: f64| t * t * (3.0 - 2.0 * t);
            let (fu, fv) = (s(u - i), s(v - j));
            let lo = at(i, j) + (at(i + 1.0, j) - at(i, j)) * fu;
            let hi = at(i, j + 1.0) + (at(i + 1.0, j + 1.0) - at(i, j + 1.0)) * fu;
            lo + (hi - lo) * fv
        };
        let coarse = (f64::from(self.extent) / 3.0).max(2.0);
        (octave(coarse, 0x51ed_270b) + 0.5 * octave(coarse / 2.0, 0x2545_f491)) / 1.5
    }

    /// The height of column (`x`, `z`) under `seed`, 0 to `relief`, and whether it is on a
    /// level part of its step: the hills scaled to `relief`, each step's lower `flat` share held
    /// at the step's floor, the rest rising evenly to the next step.
    fn height(&self, x: i32, z: i32, seed: u32) -> (i32, bool) {
        let t = self.hills(x, z, seed) * f64::from(self.relief);
        let step = f64::from(self.step);
        let (k, frac) = ((t / step).floor(), t / step - (t / step).floor());
        let (y, level) = match frac < self.flat {
            true => (k * step, true),
            false => (k * step + (frac - self.flat) / (1.0 - self.flat) * step, false),
        };
        ((y.floor() as i32).clamp(0, self.relief), level)
    }

    /// Every column, from the floor (y 0) up to its height: material 1 or 2 by its step where it
    /// is level, 3 on the slopes.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let s = self.extent;
        let mut out = vec![];
        for x in 0..s {
            for z in 0..s {
                let (h, level) = self.height(x, z, seed);
                let material = if level { 1 + (h / self.step % 2) as u16 } else { 3 };
                out.extend((0..=h).map(|y| Change { cell: [x, y, z], material }));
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

/// The colours of materials 1 to 5 (grass, darker grass, stone, red, blue), then grey for every
/// material after them.
const COLOURS: [[f32; 3]; 6] = [[0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5], [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7]];

/// A pale blue sky; full light from above, little from below, less along z than along x.
const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 32.0, "edge of the ground, cells (at least 8)"),
    ("relief", 16.0, "cells from the lowest ground to the highest (1 to extent - 1)"),
    ("flat", 0.5, "share of each terrace that is level ground (0 to 1)"),
    ("step", 4.0, "cells from one terrace to the next (1 to relief)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which hills and which edits"),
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

/// The terraces as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Terraced terrain, a heightfield: rolling hills of relief cells on an extent x extent ground cut into terraces step high, a flat share of each level (materials 1-3); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
