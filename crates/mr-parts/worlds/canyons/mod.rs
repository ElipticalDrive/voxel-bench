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
use std::any::TypeId;

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};
use crate::edits::edits;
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
}

impl Shape {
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
        }
    }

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
}

/// The colour of material 1, then grey for every material after it.
const COLOURS: [[f32; 3]; 2] = [[0.75, 0.55, 0.4], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the square plateau, cells (1 to 512)"),
    ("height", 24.0, "height of the plateau, cells (2 to 256)"),
    ("width", 3.0, "width of a slot, cells, 0 none (0 to the pitch)"),
    ("depth", 16.0, "depth of a slot, cells (0 to height - 1)"),
    ("pitch", 12.0, "cells between slots along x (2 to 256)"),
    ("cross", 0.0, "cells between slots along z, 0 none (0 to 256)"),
    ("jitter", 0.0, "most cells a slot's place is moved, 0 regular (0 to pitch - 1)"),
    ("seed", 0.0, "which jitter and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[8].max(0.0) as u32);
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

/// The canyons as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Canyons: a height field, a plateau of `size` by `size` columns `height` high cut by slots `width` wide and `depth` deep every `pitch` cells along x (and every `cross` along z, 0 = off), their places jittered by up to `jitter` cells per slot under `seed` (0 = regular); integer arithmetic alone. One surface a column, yet maximum-height mips learn nothing (every coarse cell holds plateau) so a grazing height march takes every slot as a possible hit; inside a slot two tall walls stand one width apart: long empty runs along it, none across; greedy faces are few, very large quads. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
