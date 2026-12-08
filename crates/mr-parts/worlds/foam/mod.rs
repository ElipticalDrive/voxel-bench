//! A world for stress tests: foam, the walls between Voronoi chambers in a cube of `size`
//! cells. Space is cut into blocks of `block` cells a side; block `b` holds one seed point,
//! `b block + (h % block, (h >> 10) % block, (h >> 20) % block)` with `h = hash3(hash(seed ^
//! TAG), b_x, b_y, b_z)` (`random::hash3`). A cell's distances are Manhattan distances, whole
//! numbers, to the seed points of the 27 blocks around its own (its block and its neighbours);
//! it is solid when its nearest and second nearest differ by at most `thickness`, of material
//! `1 + hash(h) % 3` by its nearest point's `h`. Integer arithmetic alone, and a cell is asked
//! alone ([`Shape::material`]) without building the whole. Every chamber is closed: a step to a
//! neighbouring cell changes each distance by one, so two face neighbours nearest to different
//! points cannot both be open. It stresses irregularity: closed chambers of every size and wall
//! direction, no period shorter than the world, so instancing, DAG merging and palettes find
//! nothing equal, while occlusion is total after one or two walls.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    the_world::lighting::sky::{self, Lighting, Lights},
    the_world::materials::{self, Coloured},
    the_world::geometry::{self, Change, Edited, Seeded},
};
use crate::random::{hash, hash3};

#[cfg(test)]
mod tests;

/// What tells the hash of a block from other hashes of the same seed.
const TAG: u32 = 0x3f0a;

/// The foam's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    block: i32,
    thickness: i32,
}

/// Of a cell: its distances to its nearest and second nearest points, and the nearest's hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Near {
    first: i32,
    second: i32,
    hash: u32,
}

impl Shape {
    /// Block `b`'s seed point under `seed`, and its hash.
    fn point(&self, seed: u32, b: [i32; 3]) -> ([i32; 3], u32) {
        let h = hash3(hash(seed ^ TAG), b[0], b[1], b[2]);
        let k = self.block as u32;
        let at = |a: usize, shift: u32| b[a] * self.block + ((h >> shift) % k) as i32;
        ([at(0, 0), at(1, 10), at(2, 20)], h)
    }

    /// Cell `c`'s nearest two of the points `point` gives the 27 blocks around its own.
    fn near(&self, c: [i32; 3], point: impl Fn([i32; 3]) -> ([i32; 3], u32)) -> Near {
        let b = c.map(|a| a.div_euclid(self.block));
        let mut n = Near { first: i32::MAX, second: i32::MAX, hash: 0 };
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let (p, h) = point([b[0] + dx, b[1] + dy, b[2] + dz]);
                    let d = (0..3).map(|a| (c[a] - p[a]).abs()).sum::<i32>();
                    if d < n.first {
                        n = Near { first: d, second: n.first, hash: h };
                    } else if d < n.second {
                        n.second = d;
                    }
                }
            }
        }
        n
    }

    /// The material of a cell whose nearest points are `n`, 0 = empty.
    fn of_near(&self, n: Near) -> u16 {
        match n.second - n.first <= self.thickness {
            true => 1 + (hash(n.hash) % 3) as u16,
            false => 0,
        }
    }

    /// The material of cell `c` under `seed`, 0 = empty: asked alone.
    fn material(&self, seed: u32, c: [i32; 3]) -> u16 {
        if c.iter().any(|&a| !(0..self.size).contains(&a)) {
            return 0;
        }
        self.of_near(self.near(c, |b| self.point(seed, b)))
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let block = at(1, 4, 64);
        Shape { size: at(0, 1, 256), block, thickness: at(2, 1, block / 2) }
    }

    /// Every wall cell, cell by cell.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for y in 0..self.size {
                for z in 0..self.size {
                    let material = self.material(seed, [x, y, z]);
                    if material != 0 {
                        out.push(Change { cell: [x, y, z], material });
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

impl Coloured for Shape {
    /// Three pale foam colours, then grey for every material after.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.9, 0.85, 0.7], [0.75, 0.85, 0.9], [0.85, 0.75, 0.8], [0.7; 3]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.7, 0.78, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.55, 0.7] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the cube, cells (1 to 256)"),
    ("block", 12.0, "edge of the blocks, each holding one chamber's point, cells (4 to 64)"),
    ("thickness", 1.0, "most difference of the two nearest distances in a wall (1 to block / 2)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "where each block's point lies and its colour, and which edits"),
];

/// The foam as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Foam: the walls between Voronoi chambers in a cube of `size` cells, one point a block of `block` cells placed by a hash of the block and `seed`, a cell solid when its Manhattan distances to its nearest and second nearest points differ by at most `thickness`, coloured by its nearest point. Irregular: closed chambers of every size and wall direction, no period shorter than the world, so instancing, DAG merging and palettes find nothing equal, while occlusion is total after one or two walls. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
