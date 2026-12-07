//! A world for stress tests: a prairie, a height field flat at one height nearly everywhere: a
//! floor of `size` by `size` columns, `floor` cells high, with rare single-column posts `tall`
//! cells above it, one column in about `rarity` by `random::hash` under `seed` (the knob's top
//! end: none, one flat floor), and `ripple`, which lifts one column in about `ripple` by exactly
//! one cell (0 = off); integer arithmetic alone. Greedy merging makes the largest possible faces
//! until ripple breaks them (the height range stays 1, the faces collapse); maximum-height mips
//! are flat except near a post, so a grazing height march skips far but must not skip a post;
//! half the view is horizon, rays that hit nothing along the whole world.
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

/// The prairie's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    floor: i32,
    tall: i32,
    rarity: u32,
    ripple: u32,
    seed: u32,
}

/// The rarity at which there are no posts.
const NONE: u32 = 65536;

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        // A ripple of 1 would lift every column, a flat floor again: its least is 2.
        let ripple = at(4, 0, 64);
        Shape {
            size: at(0, 1, 512),
            floor: at(1, 1, 128),
            // A post stands above a rippled column.
            tall: at(2, 2, 128),
            rarity: at(3, 1, NONE as i32) as u32,
            ripple: if ripple == 0 { 0 } else { ripple.max(2) as u32 },
            seed: values[5] as u32,
        }
    }

    /// Whether the column at (`x`, `z`) holds a post.
    fn post(&self, x: i32, z: i32) -> bool {
        self.rarity < NONE && hash3(self.seed, x, z, 0).is_multiple_of(self.rarity)
    }

    /// Whether the column at (`x`, `z`) is lifted by one cell.
    fn lifted(&self, x: i32, z: i32) -> bool {
        self.ripple != 0 && hash3(self.seed, x, z, 1).is_multiple_of(self.ripple)
    }

    /// The height of the column at (`x`, `z`): its cells are y 0 to one less.
    fn column(&self, x: i32, z: i32) -> i32 {
        if self.post(x, z) {
            self.floor + self.tall
        } else {
            self.floor + self.lifted(x, z) as i32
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
        (0, self.size.max(self.floor + self.tall))
    }
}

/// The colour of material 1, then grey for every material after it.
const COLOURS: [[f32; 3]; 2] = [[0.55, 0.7, 0.4], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 96.0, "edge of the square floor, cells (1 to 512)"),
    ("floor", 6.0, "height of the floor, cells (1 to 128)"),
    ("tall", 20.0, "height of a post above the floor, cells (2 to 128)"),
    ("rarity", 512.0, "one column in about this many holds a post, 65536 none (1 to 65536)"),
    ("ripple", 0.0, "one column in about this many is one cell higher, 0 none (0 to 64; 1 is 2)"),
    ("seed", 0.0, "which posts, which ripples and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[6].max(0.0) as u32);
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

/// The prairie as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A prairie, a height field flat at one height nearly everywhere: a floor of `size` by `size` columns `floor` high with rare single-column posts `tall` cells above it, one column in about `rarity` by hash under `seed` (65536 = none: one flat floor), and `ripple` lifting one column in about `ripple` by exactly one cell (0 = off); integer arithmetic alone. Stresses the largest possible merged faces against one-cell features that break them (ripple on: greedy merging collapses while the height range stays 1), maximum-height mips flat except near a post (a grazing height march skips far but must not skip a post), and a horizon filling half the view of rays that hit nothing. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
