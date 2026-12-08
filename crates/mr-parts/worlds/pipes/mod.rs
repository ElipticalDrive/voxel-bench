//! A world for stress tests: pipes, hollow square tubes with walls one cell thick running along
//! x, y and z on a grid of `pitch` cells, their inner side `bore` cells, filling a cube of `size`
//! cells; where tubes meet the junction is open inside, the rest is empty. Not a height field:
//! a viewpoint inside a tube sees long empty runs along it and a wall at once across it; thin
//! walls must be refined by a tree along their whole length while both sides are empty; every
//! distance field is small everywhere inside.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    the_world::lighting::sky::{self, Lighting, Lights},
    the_world::materials::{self, Coloured},
    the_world::geometry::{self, Built, Change},
};

#[cfg(test)]
mod tests;

/// The pipes' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    pitch: i32,
    bore: i32,
    seed: u32,
    edits: u32,
}

impl Shape {
    /// Whether coordinate `c` lies in a tube's outer side (bore and both walls).
    fn outer(&self, c: i32) -> bool {
        c % self.pitch < self.bore + 2
    }

    /// Whether coordinate `c` lies in a tube's bore.
    fn inner(&self, c: i32) -> bool {
        (1..=self.bore).contains(&(c % self.pitch))
    }

    /// Whether cell `c` is solid: in the wall of a tube along some axis and in the bore of none.
    fn solid(&self, c: [i32; 3]) -> bool {
        let across = |a: usize, f: fn(&Shape, i32) -> bool| {
            f(self, c[(a + 1) % 3]) && f(self, c[(a + 2) % 3])
        };
        (0..3).any(|a| across(a, Shape::outer)) && !(0..3).any(|a| across(a, Shape::inner))
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        // A gap of at least one cell stays between two tubes' walls.
        let pitch = at(1, 4, 64);
        Shape {
            size: at(0, 4, 128),
            pitch,
            bore: at(2, 1, pitch - 3),
            seed: values[3] as u32,
            edits: values[4].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for y in 0..self.size {
                for z in 0..self.size {
                    if self.solid([x, y, z]) {
                        out.push(Change { cell: [x, y, z], material: 1 });
                    }
                }
            }
        }
        out
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.size)
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The colour of material 1, then grey for every material after it.
    const COLOURS: &'static [[f32; 3]] = &[[0.6, 0.65, 0.7], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 48.0, "edge of the cube, cells (4 to 128)"),
    ("pitch", 12.0, "cells between the tubes' axes along each axis (4 to 64)"),
    ("bore", 5.0, "inner side of a tube, cells (1 to pitch - 3)"),
    ("seed", 0.0, "which edits"),
    ("edits", 0.0, "cells changed each value after the first"),
];

/// The pipes as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Pipes: hollow square tubes with walls one cell thick along x, y and z on a grid of `pitch` cells, inner side `bore`, in a cube of `size` cells; where tubes meet the junction is open inside, the rest empty. Not a height field: a viewpoint inside a tube sees long empty runs along it and a wall at once across it; thin walls a tree must refine along their whole length with both sides empty; distance fields small everywhere inside. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Shape>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
