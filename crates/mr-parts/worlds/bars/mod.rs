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

use mr_core::KnobDecl;

use crate::setting;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{Coloured},
    the_world::geometry::{self, Built, Change},
};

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
    edits: u32,
}

impl Shape {
    /// The material of the bar over floor cell (`x`, `z`), 0 = none: x moved back by the
    /// shear, then within `width` of a multiple of `pitch`.
    fn bar(&self, x: i32, z: i32) -> u16 {
        let x = x - if self.turn == 0 { 0 } else { z / self.turn };
        match x.rem_euclid(self.pitch) < self.width {
            false => 0,
            true => 2 + (self.alternate && x.div_euclid(self.pitch) % 2 != 0) as u16,
        }
    }
}

impl Built for Shape {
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
            edits: values[7].max(0.0) as u32,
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

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The floor's colour, the bars', the alternate bars', then grey for every material after.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.45, 0.45, 0.5], [0.9, 0.9, 0.85], [0.2, 0.2, 0.25], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 128.0, (1.0, 512.0), "edge of the square floor, cells (1 to 512)"),
    setting::size("width", 1.0, (1.0, 64.0), "width of a bar, cells (1 to 64)"),
    setting::size("pitch", 4.0, (2.0, 256.0), "cells from one bar to the next (2 to 256, at least width + 1)"),
    setting::count("turn", 16.0, (0.0, 512.0), "the bars move one cell along x per this many along z, 0 none (0 to 512)"),
    setting::size("tall", 2.0, (1.0, 64.0), "height of a bar above the floor, cells (1 to 64)"),
    setting::switch("alternate", "1: every other bar a material of its own, stripes; 0 one material"),
    setting::seed("which edits"),
    setting::edits("cells changed each value after the first"),
];

/// The bars as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "Parallel bars, the test bed of antialiasing: a floor of `size` by `size` cells one thick (material 1) carrying bars `tall` high and `width` wide every `pitch` cells along x, running the whole length along z; `turn` shears them one cell along x per `turn` cells along z (0 = aligned with the grid); every bar material 2, with `alternate` every other one material 3 (stripes); integer arithmetic alone. Stresses bars shrinking under a pixel with distance (moire and flicker in every technique at one sample a pixel: the measure for fxaa, the temporal family and supersampling), long shallow stair-step edges, and with width 1 the thinnest possible features for a walk. Then `edits` cells a value. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("size", 32.0), ("width", 1.0), ("pitch", 3.0), ("turn", 5.0), ("tall", 4.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Shape>;
}
