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
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};
use crate::edits::edits;

#[cfg(test)]
mod tests;

/// The pipes' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    pitch: i32,
    bore: i32,
    seed: u32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        // A gap of at least one cell stays between two tubes' walls.
        let pitch = at(1, 4, 64);
        Shape { size: at(0, 4, 128), pitch, bore: at(2, 1, pitch - 3), seed: values[3] as u32 }
    }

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
}

/// The colour of material 1, then grey for every material after it.
const COLOURS: [[f32; 3]; 2] = [[0.6, 0.65, 0.7], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 48.0, "edge of the cube, cells (4 to 128)"),
    ("pitch", 12.0, "cells between the tubes' axes along each axis (4 to 64)"),
    ("bore", 5.0, "inner side of a tube, cells (1 to pitch - 3)"),
    ("seed", 0.0, "which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[4].max(0.0) as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole() } else { edits(lo, s, edited, shape.seed, f) };
        f += 1;
        changes
            .iter()
            .flat_map(|c: &Change| {
                [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]
            })
            .collect()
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

/// The pipes as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Pipes: hollow square tubes with walls one cell thick along x, y and z on a grid of `pitch` cells, inner side `bore`, in a cube of `size` cells; where tubes meet the junction is open inside, the rest empty. Not a height field: a viewpoint inside a tube sees long empty runs along it and a wall at once across it; thin walls a tree must refine along their whole length with both sides empty; distance fields small everywhere inside. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
