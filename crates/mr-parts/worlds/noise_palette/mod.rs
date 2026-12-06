//! A world for stress tests: a noise palette. One solid, flat-topped box of `size` cells on
//! each edge, so its geometry is trivial, whose materials change from cell to cell: a cube of
//! `patch` cells on a side keeps one of `materials` kinds, chosen by a hash of (`seed`, the
//! patch). Whatever merges by material (greedy faces and boxes, runs, palettes and bricks, DAGs
//! that share equal subtrees) degrades from one box to one item a cell as `patch` falls to 1
//! and `materials` rises, while walks and height fields do not care: a ranking flips by one knob.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials (one for each of the `materials` kinds, by a hash) and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};
use crate::edits::edits;
use crate::random::hash3;

#[cfg(test)]
mod tests;

/// The most kinds of material: what a cell's material (a `u16`, 0 empty) holds.
const MOST: i32 = u16::MAX as i32;

/// The block's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    materials: i32,
    patch: i32,
    seed: u32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        Shape { size: at(0, 1, 256), materials: at(1, 1, MOST), patch: at(2, 1, 256), seed: values[3] as u32 }
    }

    /// The material of cell `c`, 1 to `materials`; 0 outside the block.
    fn material(&self, c: [i32; 3]) -> u16 {
        if c.iter().any(|&a| a < 0 || a >= self.size) {
            return 0;
        }
        let p = |a: i32| a.div_euclid(self.patch);
        (1 + hash3(self.seed, p(c[0]), p(c[1]), p(c[2])) % self.materials as u32) as u16
    }

    /// Every cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let n = self.size;
        let mut out = Vec::with_capacity((n * n * n) as usize);
        for x in 0..n {
            for y in 0..n {
                for z in 0..n {
                    let cell = [x, y, z];
                    out.push(Change { cell, material: self.material(cell) });
                }
            }
        }
        out
    }

    /// The colour of material `m` (1 to `materials`), by a hash of it and the seed.
    fn colour(&self, m: i32) -> [f32; 3] {
        let k = |i: u32| 0.2 + 0.7 * (hash3(self.seed, m, i as i32, 77) >> 8) as f32 / (1u32 << 24) as f32;
        [k(0), k(1), k(2)]
    }
}

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 32.0, "edge of the box, cells (1 to 256)"),
    ("materials", 8.0, "kinds of material (1 to 65535)"),
    ("patch", 1.0, "cells on a side of a patch of one material, 1 every cell by itself (1 to 256)"),
    ("seed", 0.0, "which materials where, and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[4].max(0.0) as u32);
    let mut f = 0u32;
    Box::new(move || {
        let changes = if f == 0 { shape.whole() } else { edits(0, shape.size, edited, shape.seed, f) };
        f += 1;
        changes
            .iter()
            .flat_map(|c: &Change| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32])
            .collect()
    })
}

/// The colours of its materials, each value: one for each kind.
fn colours(values: &[f64]) -> crate::Feed {
    let shape = Shape::of(values);
    Box::new(move || {
        let mut out = vec![];
        for m in 1..=shape.materials {
            mr_core::Element::write(&Material { colour: shape.colour(m) }, &mut out);
        }
        out
    })
}

/// Its lights and sky, each value.
fn lights(_: &[f64]) -> crate::Feed {
    Box::new(|| LIGHTS.words())
}

/// The noise palette as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Noise palette: one solid flat-topped box of `size` cells whose materials change by a hash, `materials` kinds, over patches of `patch` cells on a side (1 = every cell differs; `patch` = `size` gives one material). The geometry is one box, so whatever merges by material (greedy faces and boxes, runs, palettes, bricks, DAGs sharing equal subtrees) degrades from one item to one a cell as `patch` falls, while walks and height fields do not care: a ranking flip by one knob. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
