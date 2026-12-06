//! A world for stress tests: slanted sheets. A cube of `extent` cells; a cell (x, y, z) is full
//! where `(nx x + ny y + nz z) mod spacing` is under `thickness`: parallel planes at the oblique
//! integer normal (`nx`, `ny`, `nz`), one every `spacing` steps of the dot product (a sheet is
//! `thickness` steps of it thick, about `thickness / |n|` cells across), by integer arithmetic
//! alone. Axis-aligned runs and boxes find no run longer than a few cells, while a ray along the
//! sheets passes long empty slits: the hard case for runs and boxes, easy for a ray along the
//! sheets. Neighbouring sheets are different materials (three in turn).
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
use crate::edits::edits;

#[cfg(test)]
mod tests;

/// The slanted sheets' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    normal: [i32; 3],
    spacing: i32,
    thickness: i32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let normal = [values[1], values[2], values[3]].map(|v| (v as i32).clamp(-4, 4));
        let spacing = (values[4] as i32).clamp(2, 64);
        let thickness = (values[5] as i32).clamp(1, spacing);
        Shape { extent, normal, spacing, thickness }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The normal's dot product with cell `c`.
    fn dot(&self, c: [i32; 3]) -> i32 {
        (0..3).map(|i| self.normal[i] * c[i]).sum()
    }

    /// The material of cell `c`: 0 (empty), or 1 to 3 by the sheet it is in.
    fn material(&self, c: [i32; 3]) -> u16 {
        let d = self.dot(c);
        if d.rem_euclid(self.spacing) < self.thickness { (d.div_euclid(self.spacing).rem_euclid(3) + 1) as u16 } else { 0 }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let e = self.extent;
        let mut out = vec![];
        for x in 0..e {
            for y in 0..e {
                for z in 0..e {
                    let cell = [x, y, z];
                    let material = self.material(cell);
                    if material != 0 {
                        out.push(Change { cell, material });
                    }
                }
            }
        }
        out
    }
}

/// The colours of materials 1 to 3, then grey for every material after them.
const COLOURS: [[f32; 3]; 4] = [[0.8, 0.4, 0.3], [0.35, 0.65, 0.4], [0.3, 0.45, 0.8], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 64.0, "edge of the cube, cells (at least 8)"),
    ("nx", 1.0, "the normal's x, a whole number (-4 to 4)"),
    ("ny", 2.0, "the normal's y, a whole number (-4 to 4)"),
    ("nz", 3.0, "the normal's z, a whole number (-4 to 4); all three 0 is one full cube"),
    ("spacing", 12.0, "steps of the dot product from one sheet to the next (2 to 64)"),
    ("thickness", 2.0, "steps of the dot product a sheet is thick (1 to spacing: at spacing the cube is full)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which edits (the sheets are not random)"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole() } else { edits(lo, s, edited, seed, f) };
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

/// The slanted sheets as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Slanted sheets: cells full where (nx x + ny y + nz z) mod `spacing` is under `thickness`, parallel planes at an oblique integer normal, by integer arithmetic alone, three materials in turn; then `edits` cells a value. Stresses axis-aligned runs and boxes (no run longer than a few cells) while a ray along the sheets passes long empty slits. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
