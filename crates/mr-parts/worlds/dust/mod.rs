//! A world for stress tests: single grains scattered through a cube of `size` cells, none
//! touching another (a grain only at even coordinates, at `density` of them, chosen by
//! `seed`). Nothing merges: octrees and bricks pay for every grain.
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

/// The dust's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    density: f64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        Shape { size: (values[0] as i32).max(2), density: values[1].clamp(0.0, 1.0) }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.size)
    }

    /// The grain at cell `c` under `seed`, if one is there: its material.
    fn grain(&self, c: [i32; 3], seed: u32) -> Option<u16> {
        if c.iter().any(|a| a % 2 != 0) {
            return None;
        }
        let h = hash(hash(hash(seed ^ c[0] as u32).wrapping_add(c[1] as u32)).wrapping_add(c[2] as u32));
        (f64::from(h) < self.density * f64::from(u32::MAX)).then_some(1 + (h % 5) as u16)
    }

    /// Every grain.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let s = self.size;
        let mut out = vec![];
        for x in (0..s).step_by(2) {
            for y in (0..s).step_by(2) {
                for z in (0..s).step_by(2) {
                    out.extend(self.grain([x, y, z], seed).map(|material| Change { cell: [x, y, z], material }));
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

/// The colours of materials 1 to 5 (grass, darker grass, stone, red, blue), then grey for every
/// material after them.
const COLOURS: [[f32; 3]; 6] = [[0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5], [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7]];

/// A pale blue sky; full light from above, little from below, less along z than along x.
const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 32.0, "edge of the cube, cells (at least 2)"),
    ("density", 0.05, "share of the cells of even coordinates holding a grain (0 to 1)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which cells hold grains and which edits"),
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

/// The dust as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A cube of size cells holding single grains at density of its cells of even coordinates, none touching (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
