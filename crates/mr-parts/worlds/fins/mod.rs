//! A world for stress tests: fins, parallel walls one cell thick, all normal to x, in a block
//! `size` cells along x and z and `height` cells high. A wall stands at every x that is a
//! multiple of `gap + 1` (so `gap` empty cells lie between two walls), filling y from 0 to
//! `height - 1` and z from 0 to `size - 1`; wall `k` (x = k (gap + 1)) is material
//! `1 + k % 2`. Each wall cell is open instead when `hash3(seed, x, y, z) % 65536` is below
//! `q = floor(65536 holes + 1/2)` (`random::hash3`; `holes` the share of open cells, 0 to 1):
//! holes 0 is solid walls, holes 1 none. Integer arithmetic alone. Rays along the walls (along
//! y or z) travel far and rays across them (along x) stop at once; with holes the walls leak,
//! so how stepping ranks against tree techniques turns with the view direction and the share.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    the_world::lighting::sky::{self, Lighting, Lights},
    the_world::materials::{self, Coloured},
    the_world::geometry::{self, Built, Change},
};
use crate::random::hash3;

#[cfg(test)]
mod tests;

/// The fins' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    gap: i32,
    height: i32,
    /// Of 65536 wall cells, how many are open.
    open: u32,
    seed: u32,
    edits: u32,
}

impl Shape {
    /// The material of cell (`x`, `y`, `z`) in the block, 0 = empty.
    fn material(&self, x: i32, y: i32, z: i32) -> u16 {
        let wall = x % (self.gap + 1) == 0 && y < self.height;
        match wall && hash3(self.seed, x, y, z) % 65536 >= self.open {
            false => 0,
            true => 1 + (x / (self.gap + 1) % 2) as u16,
        }
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        let holes = if values[3].is_nan() { 0.0 } else { values[3].clamp(0.0, 1.0) };
        Shape {
            size: at(0, 1, 256),
            gap: at(1, 1, 64),
            height: at(2, 1, 256),
            open: (holes * 65536.0 + 0.5).floor() as u32,
            seed: values[4] as u32,
            edits: values[5].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in (0..self.size).step_by(self.gap as usize + 1) {
            for y in 0..self.height {
                for z in 0..self.size {
                    let material = self.material(x, y, z);
                    if material != 0 {
                        out.push(Change { cell: [x, y, z], material });
                    }
                }
            }
        }
        out
    }

    fn cube(&self) -> (i32, i32) {
        (0, self.size.max(self.height))
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The even walls' colour, the odd walls', then grey for every material after.
    const COLOURS: &'static [[f32; 3]] = &[[0.8, 0.75, 0.65], [0.35, 0.45, 0.6], [0.7; 3]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the block along x and z, cells (1 to 256)"),
    ("gap", 3.0, "empty cells between two walls (1 to 64)"),
    ("height", 32.0, "height of the walls, cells (1 to 256)"),
    ("holes", 0.25, "share of the wall cells open, by a hash (0 to 1)"),
    ("seed", 0.0, "which holes, and which edits"),
    ("edits", 0.0, "cells changed each value after the first"),
];

/// The fins as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Fins: parallel walls one cell thick, all normal to x, `gap` empty cells apart, `height` high and `size` long in a block `size` along x and z, alternately of two materials; each wall cell open by a hash of it and `seed` with the share `holes`. Rays along the walls travel far and rays across stop at once; with holes the walls leak, so how stepping ranks against tree techniques turns with the view direction and the share. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Shape>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
