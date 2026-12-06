//! A world for stress tests: a maze. A block of `size` by `size` maze cells per storey, each a
//! corridor `width` cells wide and as high, walls `wall` cells thick, `storeys` storeys one on
//! another (each with its own maze, a floor `wall` thick under it), all closed by an outer wall.
//! A binary-tree maze: each maze cell opens its wall to the north or to the west by one bit of
//! `random::hash3` of (`seed`, cell, storey) (the first row only west, the first column only
//! north), so each storey is a perfect maze, one connected component without a loop, and a cell
//! of the world is decided from its own maze cell's word and its neighbours' alone, by integer
//! arithmetic alone, without building the rest. From inside nearly everything is hidden behind
//! the nearest wall (the best case for what stops at the first hit and for occlusion, the worst
//! for what draws or visits every face: rasters without culling, face lists), with long
//! axis-aligned runs and large boxes (kind to greedy boxes and runs, unlike the gyroid).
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

/// The maze's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    width: i32,
    wall: i32,
    storeys: i32,
    seed: u32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        Shape {
            size: at(0, 1, 64),
            width: at(1, 1, 16),
            wall: at(2, 1, 8),
            storeys: at(3, 1, 16),
            seed: values[4] as u32,
        }
    }

    /// Cells from one maze cell to the next.
    fn pitch(&self) -> i32 {
        self.width + self.wall
    }

    /// The block's edges (x, y, z), cells: it spans 0 to each.
    fn dims(&self) -> [i32; 3] {
        let side = self.size * self.pitch() + self.wall;
        [side, self.storeys * self.pitch() + self.wall, side]
    }

    /// Whether maze cell (`i`, `k`) of `storey` opens its north wall (else its west wall);
    /// none for cell (0, 0), which opens neither.
    fn north(&self, i: i32, k: i32, storey: i32) -> bool {
        match (i > 0, k > 0) {
            (true, true) => hash3(self.seed, i, k, storey) & 1 == 1,
            (_, north) => north,
        }
    }

    /// The material of cell `c`: 0 (empty) or 1 (floor and roof), 2 (outer wall), 3 (inner).
    fn material(&self, c: [i32; 3]) -> u16 {
        let [dx, dy, dz] = self.dims();
        if c.iter().zip([dx, dy, dz]).any(|(&a, d)| a < 0 || a >= d) {
            return 0;
        }
        let (p, w) = (self.pitch(), self.wall);
        if c[1] % p < w || c[1] >= dy - w {
            return 1;
        }
        let storey = c[1] / p;
        let (i, ux, k, uz) = (c[0] / p, c[0] % p, c[2] / p, c[2] % p);
        let outer = c[0] >= dx - w || c[2] >= dz - w;
        match (ux >= w, uz >= w) {
            (true, true) => 0,
            // The wall on the north of cell (i, k), open if the cell opens north.
            (true, false) if !outer && k > 0 && self.north(i, k, storey) => 0,
            // The wall on the west of cell (i, k).
            (false, true) if !outer && i > 0 && !self.north(i, k, storey) => 0,
            _ if outer || i == 0 || k == 0 => 2,
            _ => 3,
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
}

/// The colours of materials 1 to 3, then grey for every material after them.
const COLOURS: [[f32; 3]; 4] = [[0.55, 0.5, 0.45], [0.7, 0.35, 0.3], [0.75, 0.7, 0.6], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 12.0, "maze cells along each side of a storey (1 to 64)"),
    ("width", 3.0, "corridor width and height, cells (1 to 16)"),
    ("wall", 1.0, "wall thickness, cells (1 to 8)"),
    ("storeys", 1.0, "storeys, each its own maze (1 to 16)"),
    ("seed", 0.0, "which maze, and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[5].max(0.0) as u32);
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

/// The maze as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A maze: a block of corridors `width` wide between walls `wall` thick, `size` by `size` maze cells a storey, `storeys` storeys, a binary-tree maze (each cell opens north or west by one hashed bit: a perfect maze, every cell asked alone) closed by an outer wall; then `edits` cells a value. From inside nearly everything is hidden behind the nearest wall (best for first-hit and occlusion, worst for what draws every face) with long axis-aligned runs and large boxes. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
