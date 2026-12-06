//! A world for stress tests: one huge hollow sphere of `radius` cells and `thickness` cells
//! thick, centred on cell (8, 8, 8): the shipped graphs' camera is inside. Every ray hits far;
//! nothing is near.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edits::{edits, Cell};
use crate::sphere::Sphere;

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};

#[cfg(test)]
mod tests;

/// The shell's shape, from the settings' values.
type Shape = Sphere;

impl Shape {
    /// The whole shell (no cell of it is chosen by the seed).
    fn whole(&self, _: u32) -> Vec<Change> {
        changes_of(self.cells())
    }

    fn of(values: &[f64]) -> Shape {
        let radius = (values[0] as i32).max(2);
        Sphere { radius, thickness: (values[1] as i32).clamp(1, radius) }
    }
}

/// Changes from `(cell, material)` pairs.
fn changes_of(cells: Vec<Cell>) -> Vec<Change> {
    cells.into_iter().map(|(cell, material)| Change { cell, material }).collect()
}

/// The colours of materials 1 to 5 (grass, darker grass, stone, red, blue), then grey for every
/// material after them.
const COLOURS: [[f32; 3]; 6] = [[0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5], [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7]];

/// A pale blue sky; full light from above, little from below, less along z than along x.
const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("radius", 40.0, "outer radius, cells (at least 2)"),
    ("thickness", 1.0, "cells through the shell (1 to radius)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole(seed) } else { changes_of(edits(lo, s, edited, seed, f)) };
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

/// The shell as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A hollow sphere of radius cells, thickness thick, centred on cell (8, 8, 8) (materials 1 and 5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
