//! A world for stress tests: honeycomb, thin walls between hexagonal rooms in a cube of `size`
//! cells, the hexagons in the x-z plane and the walls running the whole height. The rooms'
//! centres lie on a hexagonal grid of whole cells, `hex` cells (even) from each to its six
//! neighbours: centre (i, j) at x = i hex + (j odd ? hex / 2 : 0), z = j h, with the row
//! height h = round(hex sqrt(3) / 2) by integer square root (`(isqrt(3 hex^2) + 1) / 2`). A
//! cell belongs to the room of its nearest centre; it is a wall when its nearest and second
//! nearest centres' squared distances differ by less than `4 hex thickness` in doubled
//! coordinates (each distance from the cell's centre, `2 x + 1`, so whole numbers): its
//! centre lies nearer than `thickness / 2` to their bisector at the nominal spacing `hex`, so
//! the walls normal to x are `2 ceil(thickness / 2) - 1` cells thick and the two other
//! directions `thickness` across. The candidates are the centres of the rows `z / h - 1 ..=
//! z / h + 2` and the columns `x / hex - 1 ..= x / hex + 2`. Walls are material 1. At every y
//! a multiple of `storey` a floor (material 2) closes each room's cells except the open
//! rooms: one in [`OPEN`], those whose `hash3(hash(seed ^ TAG), i, j, y / storey) % OPEN` is
//! 0 (`random::hash3`). Integer arithmetic alone, and a cell is asked alone
//! ([`Shape::material`]) without building the whole. Two of the three wall directions run at
//! 60 degrees to the axes, stair-stepped in every cell, so greedy boxes, runs and axis-aligned
//! merging gain almost nothing while the solid share stays small; a ray meets a wall after a
//! short known distance in every horizontal direction and runs free vertically through the
//! open floors.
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

/// What tells the hash of a floor from other hashes of the same seed.
const TAG: u32 = 0x6e3c;

/// One room's floor in this many is open.
const OPEN: u32 = 4;

/// The honeycomb's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    hex: i32,
    thickness: i32,
    storey: i32,
}

impl Shape {
    /// The row height of the grid of centres.
    fn row(&self) -> i32 {
        ((3 * self.hex * self.hex).isqrt() + 1) / 2
    }

    /// What column (`x`, `z`) is in the plan: `None` a wall, else the room (i, j) of its
    /// nearest centre.
    fn plan(&self, x: i32, z: i32) -> Option<[i32; 2]> {
        let (w, h) = (self.hex, self.row());
        let (px, pz) = (2 * x + 1, 2 * z + 1);
        let (i0, j0) = (x.div_euclid(w), z.div_euclid(h));
        let (mut near, mut second) = ((i32::MAX, [0, 0]), i32::MAX);
        for j in j0 - 1..=j0 + 2 {
            for i in i0 - 1..=i0 + 2 {
                let (cx, cz) = (2 * i * w + (j & 1) * w + 1, 2 * j * h + 1);
                let d = (px - cx).pow(2) + (pz - cz).pow(2);
                if d < near.0 {
                    second = near.0;
                    near = (d, [i, j]);
                } else if d < second {
                    second = d;
                }
            }
        }
        (second - near.0 >= 4 * w * self.thickness).then_some(near.1)
    }

    /// Whether the floor of room `room` at the storey of height `y` is closed under `seed`.
    fn floored(&self, seed: u32, room: [i32; 2], y: i32) -> bool {
        let [i, j] = room;
        let h = hash3(hash(seed ^ TAG), i, j, y / self.storey);
        y % self.storey == 0 && !h.is_multiple_of(OPEN)
    }

    /// The material of cell `c` under `seed`, 0 = empty: asked alone.
    fn material(&self, seed: u32, c: [i32; 3]) -> u16 {
        let [x, y, z] = c;
        if c.iter().any(|&a| !(0..self.size).contains(&a)) {
            return 0;
        }
        match self.plan(x, z) {
            None => 1,
            Some(room) if self.floored(seed, room, y) => 2,
            Some(_) => 0,
        }
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let hex = at(1, 4, 64) & !1;
        Shape { size: at(0, 1, 256), hex, thickness: at(2, 1, hex / 2), storey: at(3, 2, 64) }
    }

    /// Every wall and floor cell, column by column.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for z in 0..self.size {
                for y in 0..self.size {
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
    /// The walls' colour, the floors', then grey for every material after.
    const COLOURS: &'static [[f32; 3]] = &[[0.85, 0.7, 0.3], [0.5, 0.45, 0.4], [0.7; 3]];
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
    ("hex", 12.0, "cells from a room's centre to each neighbour's (4 to 64, even)"),
    ("thickness", 1.0, "walls' thickness across, cells (1 to hex / 2)"),
    ("storey", 16.0, "cells from one floor to the next (2 to 64)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "which rooms' floors are open, and which edits"),
];

/// The honeycomb as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Honeycomb: thin walls `thickness` across between hexagonal rooms `hex` cells apart in the x-z plane, running the whole height of a cube of `size` cells, with a floor every `storey` cells open in one room of four by a hash of the room, the storey and `seed`. Two of the three wall directions run at 60 degrees to the axes, stair-stepped in every cell: greedy boxes, runs and axis-aligned merging gain almost nothing while the solid share stays small; a ray meets a wall after a short known distance in every horizontal direction and runs free vertically through the open floors. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
