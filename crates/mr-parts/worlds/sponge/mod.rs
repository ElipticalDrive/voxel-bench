//! A world for stress tests: a sponge, a block hollowed at every scale (the Menger rule
//! generalised). A cube of `cell * split^levels` cells: at each level a cell is cut into
//! `split` x `split` x `split` and the cells on fewer than two faces' rims (their coordinates
//! not at an end of the cut on two axes or more) are removed, the others cut again, down to
//! blocks `cell` cells wide. Skipping empty space by coarse levels helps little (every level
//! has holes), rays pass straight tunnels of every width, and the surface per volume is
//! extreme. A `skip` share of the holes is filled again as solid blocks, chosen cell by cell
//! by `seed` (0 is the exact figure; the middle hole of the whole block is never filled, so the
//! cube is never solid). The deepest blocks are stone on an edge of their cut, brick on a
//! corner; a filled hole is moss. Its world changes: first the whole world as changes from an
//! empty one; after that, `edits` cells a value, a run along x or z set to materials 0-5 (dug
//! or built), chosen by `seed` and the value's number. How it ideally looks, the same every
//! value: the colours of its materials and its lights and sky.
use std::any::TypeId;

use crate::{
    edges::{
        lights::Lights,
        materials::{self, Material},
        world_changes::{self, Change},
    },
    random::hash,
    sphere::edits,
};

#[cfg(test)]
mod tests;

/// The share `h`'s low 16 bits stand for, in [0, 1).
fn share(h: u32) -> f64 {
    f64::from(h & 0xffff) / 65536.0
}

/// A hash of `seed` and a cell with the edge of its block.
fn hash_of(seed: u32, c: [i32; 3], size: i32) -> u32 {
    let h = hash(seed.wrapping_mul(0x9e37_79b9) ^ size as u32);
    c.iter().fold(h, |h, &a| hash(h.wrapping_add(a as u32)))
}

/// The materials: stone, brick, moss.
const STONE: u16 = 1;
const BRICK: u16 = 2;
const MOSS: u16 = 3;

/// The longest edge of the cube, cells.
const EDGE: i32 = 256;

/// The sponge's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub levels: i32,
    pub split: i32,
    pub cell: i32,
    pub skip: f64,
}

impl Shape {
    pub fn of(values: &[f64]) -> Shape {
        let split = (values[1] as i32).clamp(3, 5);
        let cell = (values[2] as i32).clamp(1, 8);
        let mut s = Shape { levels: 1, split, cell, skip: 0.0 };
        let deepest = (1..).take_while(|&l| Shape { levels: l, ..s }.edge() <= EDGE).last();
        let levels = (values[0] as i32).max(1);
        s.levels = deepest.map_or(1, |d| levels.min(d));
        s.skip = if values[3].is_nan() { 0.0 } else { values[3].clamp(0.0, 1.0) };
        s
    }

    /// The cube's edge, cells.
    pub fn edge(&self) -> i32 {
        self.cell * self.split.pow(self.levels as u32)
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    pub fn cube(&self) -> (i32, i32) {
        (0, self.edge())
    }

    /// How many of a cut's coordinates `d` lie at an end of the cut.
    pub fn rims(&self, d: [i32; 3]) -> usize {
        d.iter().filter(|&&a| a == 0 || a == self.split - 1).count()
    }

    /// Whether cut cell `d` is the middle one, which is never filled again.
    fn middle(&self, d: [i32; 3]) -> bool {
        d.iter().all(|&a| a == self.split / 2)
    }

    /// The cells of the block at `at` of edge `size` (cut `split` ways, size a multiple of
    /// `split` times `cell`) under `seed`, into `out`.
    fn cut(&self, at: [i32; 3], size: i32, seed: u32, out: &mut Vec<Change>) {
        let part = size / self.split;
        for d in (0..self.split.pow(3)).map(|k| [k % self.split, k / self.split % self.split, k / self.split.pow(2)]) {
            let c: [i32; 3] = std::array::from_fn(|a| at[a] + d[a] * part);
            let rims = self.rims(d);
            if rims < 2 {
                let top = size == self.edge();
                let filled = !(top && self.middle(d)) && share(hash_of(seed ^ 0x5f0a, c, part)) < self.skip;
                if filled {
                    Shape::solid(c, part, MOSS, out);
                }
            } else if part == self.cell {
                Shape::solid(c, part, if rims == 3 { BRICK } else { STONE }, out);
            } else {
                self.cut(c, part, seed, out);
            }
        }
    }

    /// The cells of the block at `at` of edge `size`, all of `material`, into `out`.
    fn solid(at: [i32; 3], size: i32, material: u16, out: &mut Vec<Change>) {
        for x in 0..size {
            for y in 0..size {
                for z in 0..size {
                    out.push(Change { cell: [at[0] + x, at[1] + y, at[2] + z], material });
                }
            }
        }
    }

    /// The whole sponge under `seed`; each cell once.
    pub fn whole(&self, seed: u32) -> Vec<Change> {
        let mut out = vec![];
        self.cut([0; 3], self.edge(), seed, &mut out);
        out
    }
}

/// The colours of materials 1 to 3 (stone, brick, moss), then grey for every material after
/// them.
const COLOURS: [[f32; 3]; 4] = [[0.6, 0.6, 0.62], [0.7, 0.35, 0.25], [0.3, 0.55, 0.3], [0.7, 0.7, 0.7]];

/// A bright sky, so the tunnels' light falls in; sun from above, the sides between.
const LIGHTS: Lights = Lights { sky: [0.7, 0.8, 0.95], sides: [0.75, 0.6, 1.0, 0.4, 0.8, 0.55] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("levels", 4.0, "levels of hollowing (1 up to the deepest whose cube has an edge of at most 256 cells)"),
    ("split", 3.0, "how many parts a cell is cut into along each axis (3 to 5)"),
    ("cell", 1.0, "edge of the deepest blocks, cells (1 to 8)"),
    ("skip", 0.0, "share of the holes filled again as solid blocks (0 to 1; 0 is the exact figure)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which holes are filled again and which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes: Vec<Change> = if f == 0 {
            shape.whole(seed)
        } else {
            edits(lo, s, edited, seed, f).into_iter().map(|(cell, material)| Change { cell, material }).collect()
        };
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

/// The sponge as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A sponge: a block hollowed at every scale (the Menger rule generalised: each level cuts a cell into split^3 and removes those on fewer than two faces' rims), `levels` deep, its deepest blocks `cell` wide, a `skip` share of the holes filled again by seed. Long straight tunnels of every width, little to skip by coarse levels, extreme surface (materials 1-3); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
