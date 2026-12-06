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
}

/// The edge of a tile of a floor a hole takes whole.
const TILE: i32 = 4;

impl Shape {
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
        }
    }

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
}

/// The colours of materials 1 to 3, then grey for every material after them.
const COLOURS: [[f32; 3]; 4] = [[0.75, 0.7, 0.6], [0.45, 0.45, 0.5], [0.7, 0.7, 0.7], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the square, cells (8 to 256)"),
    ("storeys", 5.0, "floors, the lowest the ground (1 to 16)"),
    ("thick", 1.0, "a floor's thickness, cells (1 to 8)"),
    ("height", 9.0, "air between a floor and the next, cells (1 to 32)"),
    ("pillars", 16.0, "cells from one pillar to the next, along x and z (4 to 64)"),
    ("holes", 30.0, "share of the tiles of 4 by 4 cells that are holes in a floor, percent (0 to 100)"),
    ("seed", 0.0, "which holes, and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[7].max(0.0) as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole() } else { edits(lo, s, edited, shape.seed, f) };
        f += 1;
        changes
            .iter()
            .flat_map(|c| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32])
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

/// The overhangs as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Overhangs: `storeys` thin floors `height` cells apart joined by pillars every `pillars` cells, holes in every floor but the ground at hashed tiles (a `holes` percent), integer arithmetic alone; then `edits` cells a value. Stresses everything that assumes one surface per column (height fields, top surfaces; column runs get many spans) while most of the volume is empty air crossed by long rays. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
