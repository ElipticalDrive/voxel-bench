//! A world for stress tests: single grains scattered through a cube of `size` cells, none
//! touching another (a grain only at even coordinates, at `density` of them, chosen by
//! `seed`). Nothing merges: octrees and bricks pay for every grain.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::random::hash;
use crate::edges::{
    the_world::lighting::sky::{self, Lighting, Lights},
    the_world::materials::{self, Coloured},
    the_world::geometry::{self, Edited, Seeded, Change},
};

#[cfg(test)]
mod tests;

/// The dust's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    density: f64,
}

impl Shape {
    /// The grain at cell `c` under `seed`, if one is there: its material.
    fn grain(&self, c: [i32; 3], seed: u32) -> Option<u16> {
        if c.iter().any(|a| a % 2 != 0) {
            return None;
        }
        let h = hash(hash(hash(seed ^ c[0] as u32).wrapping_add(c[1] as u32)).wrapping_add(c[2] as u32));
        (f64::from(h) < self.density * f64::from(u32::MAX)).then_some(1 + (h % 5) as u16)
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        Shape { size: (values[0] as i32).max(2), density: values[1].clamp(0.0, 1.0) }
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

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.size)
    }
}

impl Coloured for Shape {
    /// The colours of materials 1 to 5 (grass, darker grass, stone, red, blue), then grey for every
    /// material after them.
    const COLOURS: &'static [[f32; 3]] = &[
        [0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5],
        [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7],
    ];
}

impl Lighting for Shape {
    /// A pale blue sky; full light from above, little from below, less along z than along x.
    const LIGHTS: Lights =
        Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 32.0, "edge of the cube, cells (at least 2)"),
    ("density", 0.05, "share of the cells of even coordinates holding a grain (0 to 1)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "which cells hold grains and which edits"),
];

/// The dust as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "A cube of size cells holding single grains at density of its cells of even coordinates, none touching (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
