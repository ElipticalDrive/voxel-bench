//! A world for stress tests: overhangs. A square of `size` by `size` cells with `storeys` thin
//! floors one above another, each `thick` cells thick and `height` cells of air above the one
//! below, joined by pillars 2 by 2 cells every `pillars` cells; every floor but the lowest (the
//! ground) has holes: its cells in tiles of 4 by 4, a tile a hole by a hash of (`seed`, tile,
//! floor) under the `holes` percent, by integer arithmetic alone. Everything that assumes one
//! surface per column (height fields, top surfaces) fails, column runs get many spans per
//! column, while most of the volume is empty air crossed by long rays.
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

/// The overhangs' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    storeys: i32,
    thick: i32,
    height: i32,
    pillars: i32,
    holes: u32,
    seed: u32,
    edits: u32,
}

/// The edge of a tile of a floor a hole takes whole.
const TILE: i32 = 4;

impl Shape {
    /// The block's edges (x, y, z), cells: it spans 0 to each.
    fn dims(&self) -> [i32; 3] {
        [self.size, self.storeys * (self.thick + self.height), self.size]
    }

    /// The material of cell `c`: 0 (empty), 1 (a floor) or 2 (a pillar).
    fn material(&self, c: [i32; 3]) -> u16 {
        let [dx, dy, dz] = self.dims();
        if c.iter().zip([dx, dy, dz]).any(|(&a, d)| a < 0 || a >= d) {
            return 0;
        }
        if c[0] % self.pillars < 2 && c[2] % self.pillars < 2 {
            return 2;
        }
        let (floor, up) = (c[1] / (self.thick + self.height), c[1] % (self.thick + self.height));
        let hole = floor > 0
            && hash3(self.seed, c[0].div_euclid(TILE), c[2].div_euclid(TILE), floor) % 100 < self.holes;
        (up < self.thick && !hole) as u16
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        Shape {
            size: at(0, 8, 256),
            storeys: at(1, 1, 16),
            thick: at(2, 1, 8),
            height: at(3, 1, 32),
            pillars: at(4, 4, 64),
            holes: at(5, 0, 100) as u32,
            seed: values[6] as u32,
            edits: values[7].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let [dx, dy, dz] = self.dims();
        let mut out = vec![];
        for x in 0..dx {
            for y in 0..dy {
                for z in 0..dz {
                    let cell = [x, y, z];
                    let material = self.material(cell);
                    if material != 0 {
                        out.push(Change { cell, material });
                    }
                }
            }
        }
        out
    }

    /// The edge of the cube that holds the block, for the edits.
    fn cube(&self) -> (i32, i32) {
        (0, self.dims().into_iter().max().unwrap())
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// The colours of materials 1 to 3, then grey for every material after them.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.75, 0.7, 0.6], [0.45, 0.45, 0.5], [0.7, 0.7, 0.7], [0.7, 0.7, 0.7]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 64.0, (8.0, 256.0), "edge of the square, cells (8 to 256)"),
    setting::size("storeys", 5.0, (1.0, 16.0), "floors, the lowest the ground (1 to 16)"),
    setting::size("thick", 1.0, (1.0, 8.0), "a floor's thickness, cells (1 to 8)"),
    setting::size("height", 9.0, (1.0, 32.0), "air between a floor and the next, cells (1 to 32)"),
    setting::size("pillars", 16.0, (4.0, 64.0), "cells from one pillar to the next, along x and z (4 to 64)"),
    setting::count("holes", 30.0, (0.0, 100.0), "share of the tiles of 4 by 4 cells that are holes in a floor, percent (0 to 100)"),
    setting::seed("which holes, and which edits"),
    setting::edits("cells changed each value after the first"),
];

/// The overhangs as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "Overhangs: `storeys` thin floors `height` cells apart joined by pillars every `pillars` cells, holes in every floor but the ground at hashed tiles (a `holes` percent), integer arithmetic alone; then `edits` cells a value. Stresses everything that assumes one surface per column (height fields, top surfaces; column runs get many spans) while most of the volume is empty air crossed by long rays. Colours, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] =
        &[("size", 32.0), ("storeys", 3.0), ("height", 5.0), ("pillars", 8.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Shape>;
}
