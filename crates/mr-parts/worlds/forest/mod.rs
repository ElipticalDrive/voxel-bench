//! A world for stress tests: a forest. Rolling ground of `extent` by `extent` cells (solid from
//! y 0 up to a height that rises and falls in long waves, at most `extent` / 8 cells, placed by
//! `seed`), and on it trees: one in every square of a grid sized so that there are about `trees`
//! trees per 100 columns, at a place in its square chosen by `seed` (never next to another
//! trunk). Each tree is a trunk one cell thin, `low` to `high` cells tall, standing on the
//! ground, and a canopy around its top: a ball `canopy` cells in radius of which a `leaves`
//! share of the cells are leaves (by `seed`), the rest holes. Rays pass many near misses and thin
//! occluders: hard for coarse skipping, easy for none.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::{any::TypeId, collections::HashSet};

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};

#[cfg(test)]
mod tests;

/// An integer hash.
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// A hash of `seed` and three integers.
fn hash3(seed: u32, a: i32, b: i32, c: i32) -> u32 {
    hash(hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ a as u32).wrapping_add(b as u32)) ^ c as u32)
}

/// The share `h`'s low 16 bits stand for, in [0, 1).
fn share(h: u32) -> f64 {
    f64::from(h & 0xffff) / 65536.0
}

/// The materials: grass on top of the ground, soil under it, bark, and two kinds of leaves.
const GRASS: u16 = 1;
const SOIL: u16 = 2;
const BARK: u16 = 3;
const LEAVES: [u16; 2] = [4, 5];

/// One tree: its trunk's column, the ground's height under it (the trunk's lowest cell), its
/// trunk's top cell's height, and its leaves' material.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tree {
    x: i32,
    z: i32,
    ground: i32,
    top: i32,
    leaves: u16,
}

/// The forest's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    /// The edge of the grid's squares, one tree in each.
    spacing: i32,
    low: i32,
    high: i32,
    canopy: i32,
    leaves: f64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let trees = if values[1].is_nan() { 0.0 } else { values[1] };
        let spacing = if trees > 0.0 { (10.0 / trees.sqrt()).round().clamp(3.0, extent as f64) as i32 } else { extent };
        let high = (values[3] as i32).clamp(1, extent - 1);
        let low = (values[2] as i32).clamp(1, high);
        let canopy = (values[4] as i32).clamp(1, extent / 4);
        let leaves = if values[5].is_nan() { 0.0 } else { values[5].clamp(0.0, 1.0) };
        Shape { extent, spacing, low, high, canopy, leaves }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The ground's height at column (`x`, `z`) under `seed`: its cells are y 0 to below it, 1
    /// to 1 + `extent` / 8.
    fn ground(&self, x: i32, z: i32, seed: u32) -> i32 {
        let hills = self.extent / 8;
        let phase = |k: u32| share(hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(k))) * std::f64::consts::TAU;
        let t = ((x as f64 * 0.31 + phase(1)).sin() + (z as f64 * 0.23 + phase(2)).sin() + 2.0) / 4.0;
        1 + ((t * (hills + 1) as f64) as i32).min(hills)
    }

    /// Its trees under `seed`, one a square of the grid, whose trunk lies inside the cube.
    fn trees(&self, seed: u32) -> Vec<Tree> {
        let (s, c) = (self.extent, self.spacing);
        let squares = (s + c - 1) / c;
        let mut out = vec![];
        for i in 0..squares {
            for j in 0..squares {
                let h = hash3(seed, i, j, 0x7733);
                // Offsets 0 to c - 2: trunks of neighbouring squares are at least 2 cells apart.
                let (x, z) = (i * c + (h % (c - 1) as u32) as i32, j * c + ((h >> 8) % (c - 1) as u32) as i32);
                if x >= s || z >= s {
                    continue;
                }
                let ground = self.ground(x, z, seed);
                let tall = self.low + (hash(h) % (self.high - self.low + 1) as u32) as i32;
                let top = (ground + tall - 1).min(s - 1);
                if top >= ground {
                    out.push(Tree { x, z, ground, top, leaves: LEAVES[(h >> 20) as usize % 2] });
                }
            }
        }
        out
    }

    /// The cells of tree `t`'s canopy inside the cube: the ball of radius `canopy` around its
    /// trunk's top.
    fn canopy_of(&self, t: &Tree) -> impl Iterator<Item = [i32; 3]> + '_ {
        let (r, s) = (self.canopy, self.extent);
        let t = *t;
        (-r..=r)
            .flat_map(move |dx| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dz| [dx, dy, dz])))
            .filter(move |d| d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r + r)
            .map(move |d| [t.x + d[0], t.top + d[1], t.z + d[2]])
            .filter(move |c| c.iter().all(|&a| (0..s).contains(&a)))
    }

    /// Whether cell `c`, in a canopy, is a leaf under `seed` (else a hole).
    fn leaf(&self, c: [i32; 3], seed: u32) -> bool {
        share(hash3(seed ^ 0x1eaf, c[0], c[1], c[2])) < self.leaves
    }

    /// The ground (grass on top, soil under), then every trunk, then every canopy's leaves in
    /// cells nothing else fills; each cell once.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let s = self.extent;
        let mut out = vec![];
        for x in 0..s {
            for z in 0..s {
                let g = self.ground(x, z, seed);
                out.extend((0..g).map(|y| Change { cell: [x, y, z], material: if y == g - 1 { GRASS } else { SOIL } }));
            }
        }
        let trees = self.trees(seed);
        let mut filled: HashSet<[i32; 3]> = HashSet::new();
        for t in &trees {
            for y in t.ground..=t.top {
                filled.insert([t.x, y, t.z]);
                out.push(Change { cell: [t.x, y, t.z], material: BARK });
            }
        }
        for t in &trees {
            for c in self.canopy_of(t) {
                if c[1] >= self.ground(c[0], c[2], seed) && self.leaf(c, seed) && filled.insert(c) {
                    out.push(Change { cell: c, material: t.leaves });
                }
            }
        }
        out
    }
}

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the cube of edge `s` from `lo` on each axis, so no cell appears twice.
fn edits(lo: i32, s: i32, n: u32, seed: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let at = |i: u32| k(f.wrapping_mul(4).wrapping_add(i)) % s;
    let (y, a, b) = (at(0), at(1), at(2));
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            Change { cell, material: (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16 }
        })
        .collect()
}

/// The colours of materials 1 to 5 (grass, soil, bark, dark and light leaves), then grey for
/// every material after them.
const COLOURS: [[f32; 3]; 6] = [
    [0.35, 0.55, 0.22],
    [0.42, 0.3, 0.18],
    [0.33, 0.23, 0.14],
    [0.13, 0.38, 0.14],
    [0.42, 0.62, 0.2],
    [0.7, 0.7, 0.7],
];

/// A soft blue sky; warm light from above, little from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.6, 0.75, 0.9], sides: [0.75, 0.7, 1.0, 0.35, 0.6, 0.7] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 48.0, "edge of the ground, cells (at least 8)"),
    ("trees", 2.0, "trees per 100 columns of ground (0 to 11: one in every square of a grid 3 to extent cells wide)"),
    ("low", 6.0, "the shortest a trunk may be, cells (1 to high)"),
    ("high", 16.0, "the tallest a trunk may be, cells (1 to extent - 1)"),
    ("canopy", 3.0, "radius of a canopy around its trunk's top, cells (1 to extent / 4)"),
    ("leaves", 0.6, "share of a canopy's cells that are leaves, the rest holes (0 to 1)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "the ground's waves, where the trees stand, their heights, their leaves and which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole(seed) } else { edits(lo, s, edited, seed, f) };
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

/// The forest as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A forest: rolling ground (grass, soil), about `trees` trees per 100 columns, each a trunk one cell thin low to high tall and a ball of leaves canopy in radius with a `leaves` share filled, the rest holes (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
