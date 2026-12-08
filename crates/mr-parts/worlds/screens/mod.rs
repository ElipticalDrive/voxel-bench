//! A world for stress tests: screens, parallel walls one cell thick, all normal to x, each
//! pierced by a regular grid of square windows, in a cube of `size` cells. A wall stands at
//! every x that is a multiple of `spacing`, filling y and z from 0 to `size - 1`; wall `k`
//! (x = k spacing) is material `1 + k % 2`. Across a wall the window grid repeats every
//! `p = bar + window` cells on y and on z: of each period the first `bar` cells are bar, the
//! next `window` are window. Wall `k`'s grid is shifted by `o_a = hash3(seed, k, a, TAG) %
//! (shift + 1)` cells on axis `a` (0 = y, 1 = z; `random::hash3`), so a cell of it is open when
//! both `(y + o_0) % p` and `(z + o_1) % p` are at least `bar`. Integer arithmetic alone, and a
//! cell is asked alone ([`Shape::material`]) without building the whole. Seen along x, a ray
//! passes many windows before it meets a bar: whatever culls by the first wall fails, coarse
//! levels are all mixed (mips and trees refine at every wall), rasters overdraw every wall, and
//! skipping empty space gains little between close walls; at shift 0 the windows line up and
//! far rays run free, so the two ends of the one knob flip rankings.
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
use crate::random::hash3;

#[cfg(test)]
mod tests;

/// What tells the hash of a wall's shift from other hashes of the same seed.
const TAG: i32 = 0x5c3e;

/// The screens' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    spacing: i32,
    window: i32,
    bar: i32,
    shift: i32,
}

impl Shape {
    /// The shift of wall `k`'s window grid on y and on z under `seed`.
    fn offsets(&self, seed: u32, k: i32) -> [i32; 2] {
        [0, 1].map(|a| (hash3(seed, k, a, TAG) % (self.shift as u32 + 1)) as i32)
    }

    /// The material of cell `c` under `seed`, 0 = empty: asked alone.
    fn material(&self, seed: u32, c: [i32; 3]) -> u16 {
        let [x, y, z] = c;
        if c.iter().any(|&a| !(0..self.size).contains(&a)) || x % self.spacing != 0 {
            return 0;
        }
        let k = x / self.spacing;
        let [oy, oz] = self.offsets(seed, k);
        let p = self.bar + self.window;
        match (y + oy) % p >= self.bar && (z + oz) % p >= self.bar {
            true => 0,
            false => 1 + (k % 2) as u16,
        }
    }
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let (window, bar) = (at(2, 1, 64), at(3, 1, 64));
        Shape {
            size: at(0, 1, 256),
            spacing: at(1, 2, 64),
            window,
            bar,
            shift: at(4, 0, window + bar - 1),
        }
    }

    /// Every bar cell of every wall, wall by wall.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let mut out = vec![];
        for x in (0..self.size).step_by(self.spacing as usize) {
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
    /// The even walls' colour, the odd walls', then grey for every material after.
    const COLOURS: &'static [[f32; 3]] = &[[0.75, 0.7, 0.6], [0.4, 0.5, 0.45], [0.7; 3]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.55, 0.7] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the cube, cells (1 to 256)"),
    ("spacing", 4.0, "cells from one wall to the next along x (2 to 64)"),
    ("window", 3.0, "edge of a square window, cells (1 to 64)"),
    ("bar", 1.0, "width of the bars between windows, cells (1 to 64)"),
    ("shift", 3.0, "most cells a wall's window grid is shifted by (0 to window + bar - 1)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "each wall's shift, and which edits"),
];

/// The screens as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Screens: parallel walls one cell thick, normal to x, `spacing` apart in a cube of `size` cells, alternately of two materials, each pierced by a grid of square windows `window` wide between bars `bar` wide, each wall's grid shifted by a hash of it and `seed` by up to `shift` cells. Seen along x a ray passes many windows before it meets a bar: culling by the first wall fails, coarse levels are all mixed (mips and trees refine at every wall), rasters overdraw every wall and empty-space skipping gains little; at shift 0 the windows line up and far rays run free, so the knob's two ends flip rankings. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
