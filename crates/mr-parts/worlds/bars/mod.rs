//! A world for stress tests: parallel bars, the test bed of antialiasing. A floor of `size` by
//! `size` cells, one cell thick (material 1), carrying bars `tall` cells high and `width` cells
//! wide that repeat every `pitch` cells along x and run the whole length along z; `turn` shears
//! them: the bars move one cell along x for every `turn` cells along z (0 = along z, aligned
//! with the grid), so their edges cross the pixels at shallow angles. Every bar is material 2,
//! or with `alternate` on every other bar material 3 (stripes). Integer arithmetic alone.
//! The bars shrink under a pixel with distance: moire and flicker in every technique at one
//! sample a pixel (the measure for fxaa, the temporal family and supersampling); long shallow
//! stair-step edges; with width 1 the thinnest possible features for a walk.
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

/// The bars' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    width: i32,
    pitch: i32,
    turn: i32,
    tall: i32,
    alternate: bool,
    seed: u32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let width = at(1, 1, 64);
        Shape {
            size: at(0, 1, 512),
            width,
            // A gap of at least one cell between bars.
            pitch: at(2, 2, 256).max(width + 1),
            turn: at(3, 0, 512),
            tall: at(4, 1, 64),
            alternate: at(5, 0, 1) == 1,
            seed: values[6] as u32,
        }
    }

    /// The material of the bar over floor cell (`x`, `z`), 0 = none: x moved back by the
    /// shear, then within `width` of a multiple of `pitch`.
    fn bar(&self, x: i32, z: i32) -> u16 {
        let x = x - if self.turn == 0 { 0 } else { z / self.turn };
        match x.rem_euclid(self.pitch) < self.width {
            false => 0,
            true => 2 + (self.alternate && x.div_euclid(self.pitch) % 2 != 0) as u16,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for z in 0..self.size {
                out.push(Change { cell: [x, 0, z], material: 1 });
                let material = self.bar(x, z);
                if material != 0 {
                    (1..=self.tall).for_each(|y| out.push(Change { cell: [x, y, z], material }));
                }
            }
        }
        out
    }

    /// The edge of the cube that holds the block, for the edits.
    fn cube(&self) -> (i32, i32) {
        (0, self.size.max(self.tall + 1))
    }
}

/// The floor's colour, the bars', the alternate bars', then grey for every material after.
const COLOURS: [[f32; 3]; 4] =
    [[0.45, 0.45, 0.5], [0.9, 0.9, 0.85], [0.2, 0.2, 0.25], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 128.0, "edge of the square floor, cells (1 to 512)"),
    ("width", 1.0, "width of a bar, cells (1 to 64)"),
    ("pitch", 4.0, "cells from one bar to the next (2 to 256, at least width + 1)"),
    ("turn", 16.0, "the bars move one cell along x per this many along z, 0 none (0 to 512)"),
    ("tall", 2.0, "height of a bar above the floor, cells (1 to 64)"),
    ("alternate", 0.0, "1: every other bar a material of its own, stripes; 0 one material"),
    ("seed", 0.0, "which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[7].max(0.0) as u32);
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

/// The bars as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Parallel bars, the test bed of antialiasing: a floor of `size` by `size` cells one thick (material 1) carrying bars `tall` high and `width` wide every `pitch` cells along x, running the whole length along z; `turn` shears them one cell along x per `turn` cells along z (0 = aligned with the grid); every bar material 2, with `alternate` every other one material 3 (stripes); integer arithmetic alone. Stresses bars shrinking under a pixel with distance (moire and flicker in every technique at one sample a pixel: the measure for fxaa, the temporal family and supersampling), long shallow stair-step edges, and with width 1 the thinnest possible features for a walk. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
