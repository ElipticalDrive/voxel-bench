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

use mr_core::KnobDecl;

use crate::setting;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{Coloured},
    the_world::geometry::{self, Edited, Seeded, Change},
};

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
    /// The normal's dot product with cell `c`.
    fn dot(&self, c: [i32; 3]) -> i32 {
        (0..3).map(|i| self.normal[i] * c[i]).sum()
    }

    /// The material of cell `c`: 0 (empty), or 1 to 3 by the sheet it is in.
    fn material(&self, c: [i32; 3]) -> u16 {
        let d = self.dot(c);
        if d.rem_euclid(self.spacing) < self.thickness { (d.div_euclid(self.spacing).rem_euclid(3) + 1) as u16 } else { 0 }
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let normal = [values[1], values[2], values[3]].map(|v| (v as i32).clamp(-4, 4));
        let spacing = (values[4] as i32).clamp(2, 64);
        let thickness = (values[5] as i32).clamp(1, spacing);
        Shape { extent, normal, spacing, thickness }
    }

    /// Every full cell, as changes.
    fn whole(&self, _: u32) -> Vec<Change> {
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

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }
}

impl Coloured for Shape {
    /// The colours of materials 1 to 3, then grey for every material after them.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.8, 0.4, 0.3], [0.35, 0.65, 0.4], [0.3, 0.45, 0.8], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("extent", 64.0, (8.0, 256.0), "edge of the cube, cells (at least 8)"),
    setting::count("nx", 1.0, (-4.0, 4.0), "the normal's x, a whole number (-4 to 4)"),
    setting::count("ny", 2.0, (-4.0, 4.0), "the normal's y, a whole number (-4 to 4)"),
    setting::count("nz", 3.0, (-4.0, 4.0), "the normal's z, a whole number (-4 to 4); all three 0 is one full cube"),
    setting::size("spacing", 12.0, (2.0, 64.0), "steps of the dot product from one sheet to the next (2 to 64)"),
    setting::size("thickness", 2.0, (1.0, 64.0), "steps of the dot product a sheet is thick (1 to spacing: at spacing the cube is full)"),
    setting::edits("cells changed each value after the first"),
    setting::seed("which edits (the sheets are not random)"),
];

/// The slanted sheets as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "Slanted sheets: cells full where (nx x + ny y + nz z) mod `spacing` is under `thickness`, parallel planes at an oblique integer normal, by integer arithmetic alone, three materials in turn; then `edits` cells a value. Stresses axis-aligned runs and boxes (no run longer than a few cells) while a ray along the sheets passes long empty slits. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("extent", 32.0), ("spacing", 8.0), ("thickness", 2.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Edited<Shape>>;
}
