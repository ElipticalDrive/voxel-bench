//! A world for stress tests: canyons, a height field. A plateau of `size` by `size` cells,
//! `height` cells high, cut by slots `width` cells wide and `depth` cells deep every `pitch` cells
//! along x (the slots run along z) and, when `cross` is not 0, every `cross` cells along z too;
//! the slots' places jittered by up to `jitter` cells by `random::hash` per slot under `seed`
//! (0 = regular), integer arithmetic alone. One surface a column, yet maximum-height mips learn
//! nothing (every coarse cell holds plateau), so a height march at a grazing angle takes every
//! slot as a possible hit; from inside a slot two tall walls stand one `width` apart over empty:
//! long empty runs along the slot, none across it; greedy faces are few and very large quads.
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
use crate::random::hash3;

#[cfg(test)]
mod tests;

/// The canyons' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    height: i32,
    width: i32,
    depth: i32,
    pitch: i32,
    cross: i32,
    jitter: i32,
    seed: u32,
    edits: u32,
}

impl Shape {
    /// Whether coordinate `c` along `axis` (0 = x, 1 = z) lies in a slot of that axis, whose
    /// slots stand every `every` cells (0: none).
    fn slotted(&self, axis: i32, every: i32, c: i32) -> bool {
        if every == 0 || self.width == 0 {
            return false;
        }
        // Slot k starts at k * every plus its jitter, under a width, so only k and k - 1 reach c.
        let near = c / every;
        (near - 1..=near).any(|k| {
            let start = k * every + (hash3(self.seed, axis, k, 0) % (self.jitter as u32 + 1)) as i32;
            (start..start + self.width).contains(&c)
        })
    }

    /// The height of the column at (`x`, `z`): its cells are y 0 to one less.
    fn column(&self, x: i32, z: i32) -> i32 {
        let cut = self.slotted(0, self.pitch, x) || self.slotted(1, self.cross, z);
        if cut { self.height - self.depth } else { self.height }
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let (height, pitch) = (at(1, 2, 256), at(4, 2, 256));
        // A slot is at most a pitch wide and never reaches the ground: one cell stays solid.
        let cross = at(5, 0, 256);
        let narrowest = if cross == 0 { pitch } else { pitch.min(cross.max(2)) };
        Shape {
            size: at(0, 1, 512),
            height,
            width: at(2, 0, narrowest),
            depth: at(3, 0, height - 1),
            pitch,
            cross,
            jitter: at(6, 0, narrowest - 1),
            seed: values[7] as u32,
            edits: values[8].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for z in 0..self.size {
                for y in 0..self.column(x, z) {
                    out.push(Change { cell: [x, y, z], material: 1 });
                }
            }
        }
        out
    }

    /// The edge of the cube that holds the block, for the edits.
    fn cube(&self) -> (i32, i32) {
        (0, self.size.max(self.height))
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The colour of material 1, then grey for every material after it.
    const COLOURS: &'static [[f32; 3]] = &[[0.75, 0.55, 0.4], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 64.0, (1.0, 512.0), "edge of the square plateau, cells (1 to 512)"),
    setting::size("height", 24.0, (2.0, 256.0), "height of the plateau, cells (2 to 256)"),
    setting::count("width", 3.0, (0.0, 64.0), "width of a slot, cells, 0 none (0 to the pitch)"),
    setting::count("depth", 16.0, (0.0, 255.0), "depth of a slot, cells (0 to height - 1)"),
    setting::size("pitch", 12.0, (2.0, 256.0), "cells between slots along x (2 to 256)"),
    setting::count("cross", 0.0, (0.0, 256.0), "cells between slots along z, 0 none (0 to 256)"),
    setting::count("jitter", 0.0, (0.0, 255.0), "most cells a slot's place is moved, 0 regular (0 to pitch - 1)"),
    setting::seed("which jitter and which edits"),
    setting::edits("cells changed each value after the first"),
];

/// The canyons as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "Canyons: a height field, a plateau of `size` by `size` columns `height` high cut by slots `width` wide and `depth` deep every `pitch` cells along x (and every `cross` along z, 0 = off), their places jittered by up to `jitter` cells per slot under `seed` (0 = regular); integer arithmetic alone. One surface a column, yet maximum-height mips learn nothing (every coarse cell holds plateau) so a grazing height march takes every slot as a possible hit; inside a slot two tall walls stand one width apart: long empty runs along it, none across; greedy faces are few, very large quads. Then `edits` cells a value. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("size", 24.0), ("height", 10.0), ("width", 2.0), ("depth", 6.0), ("pitch", 6.0), ("cross", 8.0), ("jitter", 2.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Shape>;
}
