//! A world for stress tests: stairs, a diagonal staircase field, a height field. A ground of
//! `size` by `size` cells whose column at (x, z) is solid from y 0 up to a height of 1 plus the
//! sum of x over `run` and z over `slant`, modulo `rise` (the height rises one cell every `run`
//! cells along x and, when `slant` is not 0, one every `slant` cells along z, and wraps after
//! `rise`), integer arithmetic alone. One surface a column, the best case for columns and height
//! mips, while every step is a silhouette edge and its faces are long thin strips (a riser of
//! one cell by `run` or `slant` long): a test bed for antialiasing along near-horizontal and
//! near-vertical edges at a stated pitch, kind to runs along one axis and unkind along the
//! other.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.

use mr_core::KnobDecl;

use crate::setting;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{Coloured},
    the_world::geometry::{self, Built, Change},
};

#[cfg(test)]
mod tests;

/// The stairs' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    run: i32,
    slant: i32,
    rise: i32,
    seed: u32,
    edits: u32,
}

impl Shape {
    /// The height of the column at (`x`, `z`): its cells are y 0 to one less.
    fn height(&self, x: i32, z: i32) -> i32 {
        let along_z = if self.slant > 0 { z / self.slant } else { 0 };
        1 + (x / self.run + along_z) % self.rise
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        Shape {
            size: at(0, 1, 512),
            run: at(1, 1, 64),
            slant: at(2, 0, 64),
            rise: at(3, 1, 256),
            seed: values[4] as u32,
            edits: values[5].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for z in 0..self.size {
                for y in 0..self.height(x, z) {
                    out.push(Change { cell: [x, y, z], material: 1 });
                }
            }
        }
        out
    }

    /// The edge of the cube that holds the block, for the edits.
    fn cube(&self) -> (i32, i32) {
        (0, self.size.max(self.rise))
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The colour of material 1, then grey for every material after it.
    const COLOURS: &'static [[f32; 3]] = &[[0.7, 0.65, 0.55], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 64.0, (1.0, 512.0), "edge of the square ground, cells (1 to 512)"),
    setting::size("run", 4.0, (1.0, 64.0), "cells along x for each cell of rise (1 to 64)"),
    setting::count("slant", 0.0, (0.0, 64.0), "cells along z for each cell of rise, 0 none (0 to 64)"),
    setting::size("rise", 16.0, (1.0, 256.0), "steps before the height wraps to the lowest (1 to 256)"),
    setting::seed("which edits"),
    setting::edits("cells changed each value after the first"),
];

/// The stairs as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "Stairs: a diagonal staircase height field of `size` by `size` columns, the height rising one cell every `run` cells along x and every `slant` cells along z (0 = off), wrapping after `rise` steps; integer arithmetic alone. One surface a column (best case for columns and height mips) while every step is a silhouette and its faces long thin strips: a test bed for antialiasing along near-horizontal and near-vertical edges at a stated pitch, kind to runs along one axis and unkind along the other. Then `edits` cells a value. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("size", 24.0), ("run", 3.0), ("slant", 5.0), ("rise", 6.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Shape>;
}
