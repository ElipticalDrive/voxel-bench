//! A world for stress tests: helix, spiral stairs around a grid of pillars in a cube of `size`
//! cells. The cube is cut along x and z into squares of `spacing` cells; square (i, j) holds a
//! pillar one cell across at (i spacing + spacing / 2, j spacing + spacing / 2), from y 0 to
//! the top (material 1), and around it a stair: the square rings of the cells `r` = 1 to
//! `width` cells from the pillar (Chebyshev distance), each walked once around by its index
//! `t` in 0 .. 8 r ([`round`]), its sector `t storey / (8 r)` the step it belongs to. A cell at
//! height y is a step's when its sector is `(y + phase) % storey`: the stair climbs one cell a
//! step and one storey of `storey` cells a turn, each step one cell thick (material
//! `2 + y / storey % 2`). By `h = hash3(seed, i, j, TAG)` (`random::hash3`), the pillar's phase
//! is `h % storey` and its stair turns the other way when `hash(h)` is odd (`t` taken as
//! `8 r - 1 - t`). `width` is held to 1 ..= (spacing - 2) / 2, so no two stairs touch. Integer
//! arithmetic alone, and a cell is asked alone ([`Shape::material`]) without building the
//! whole. What gains from large axis-aligned boxes and runs gains little: every column of a
//! stair holds one short span a storey, so many spans a column, and greedy boxes are one step
//! across; faces of all six directions are in every view, with long free rays between pillars.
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

/// What tells the hash of a pillar from other hashes of the same seed.
const TAG: i32 = 0x4e71;

/// The index of offset `d` from a pillar on its square ring `r = max(|d_x|, |d_z|) >= 1`,
/// walking it once round from just past (r, -r): up the side x = r, back along z = r, down
/// x = -r, along z = -r; 0 to 8 r - 1.
fn round(d: [i32; 2]) -> i32 {
    let [dx, dz] = d;
    let r = dx.abs().max(dz.abs());
    match () {
        _ if dx == r && dz > -r => dz + r - 1,
        _ if dz == r => 2 * r + (r - 1 - dx),
        _ if dx == -r => 4 * r + (r - 1 - dz),
        _ => 6 * r + (dx + r - 1),
    }
}

/// The stairs' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    spacing: i32,
    width: i32,
    storey: i32,
}

/// One pillar's stair: where its steps start and which way it turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Turn {
    phase: i32,
    reversed: bool,
}

impl Shape {
    /// The stair of the pillar of square (`i`, `j`) under `seed`.
    fn turn(&self, seed: u32, i: i32, j: i32) -> Turn {
        let h = hash3(seed, i, j, TAG);
        Turn { phase: (h % self.storey as u32) as i32, reversed: hash(h) % 2 == 1 }
    }

    /// Whether offset `d` from a pillar at height `y` is a step of stair `turn`.
    fn step(&self, turn: Turn, d: [i32; 2], y: i32) -> bool {
        let r = d[0].abs().max(d[1].abs());
        if r == 0 || r > self.width {
            return false;
        }
        let t = round(d);
        let t = if turn.reversed { 8 * r - 1 - t } else { t };
        t * self.storey / (8 * r) == (y + turn.phase) % self.storey
    }

    /// The material of cell `c` under `seed`, 0 = empty: asked alone.
    fn material(&self, seed: u32, c: [i32; 3]) -> u16 {
        let [x, y, z] = c;
        if c.iter().any(|&a| !(0..self.size).contains(&a)) {
            return 0;
        }
        let (i, j, half) = (x / self.spacing, z / self.spacing, self.spacing / 2);
        let d = [x - i * self.spacing - half, z - j * self.spacing - half];
        match d == [0, 0] {
            true => 1,
            false if self.step(self.turn(seed, i, j), d, y) => 2 + (y / self.storey % 2) as u16,
            false => 0,
        }
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let spacing = at(1, 4, 64);
        Shape {
            size: at(0, 1, 256),
            spacing,
            width: at(2, 1, (spacing - 2) / 2),
            storey: at(3, 2, 64),
        }
    }

    /// Every pillar and stair cell, pillar by pillar.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let (w, half) = (self.width, self.spacing / 2);
        let n = (self.size + self.spacing - 1) / self.spacing;
        let mut out = vec![];
        for i in 0..n {
            for j in 0..n {
                for dx in -w..=w {
                    for dz in -w..=w {
                        let (x, z) = (i * self.spacing + half + dx, j * self.spacing + half + dz);
                        for y in 0..self.size {
                            let material = self.material(seed, [x, y, z]);
                            if material != 0 {
                                out.push(Change { cell: [x, y, z], material });
                            }
                        }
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
    /// The pillars' colour, the even storeys' steps', the odd storeys', then grey for every
    /// material after.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.5, 0.45, 0.4], [0.8, 0.65, 0.45], [0.55, 0.6, 0.75], [0.7; 3]];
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
    ("spacing", 16.0, "edge of the squares, each holding one pillar, cells (4 to 64)"),
    ("width", 4.0, "cells from the pillar to a stair's outer edge (1 to (spacing - 2) / 2)"),
    ("storey", 12.0, "steps a turn, the height of one storey, cells (2 to 64)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "each stair's starting step and turning, and which edits"),
];

/// The helix as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Helix: spiral stairs, one around each of a grid of pillars `spacing` apart in a cube of `size` cells, `width` cells wide, climbing one cell a step and `storey` steps a turn along square rings, each stair's starting step and its turning by a hash of its pillar and `seed`. Large axis-aligned boxes and runs gain little (one short span a storey in every column, boxes one step across); faces of all six directions in every view, long free rays between the pillars. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
