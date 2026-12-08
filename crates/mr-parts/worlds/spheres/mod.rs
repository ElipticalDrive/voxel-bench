//! A world for stress tests: spheres, balls on a jittered grid in a cube of `size` cells. The
//! cube is cut into grid cells of `spacing` cells on each axis; grid cell `g` (a cell's
//! coordinates divided by `spacing`, rounded down) holds one ball, by `h = hash3(seed, g)`
//! (`random::hash3`): its radius `r = 1 + h % radius`, its centre `g spacing + o` with
//! `o_a = r + hash(h + 1 + a) % (spacing - 2 r)` on axis `a` (0 = x, 1 = y, 2 = z), so the ball
//! stays inside its grid cell and no two touch, and its material `1 + hash(h + 4) % 4`. A cell is
//! solid when the sum of the squares of its offsets from its grid cell's centre is at most
//! `r * r`, with that ball's material; `radius` is held to 1 ..= (spacing - 1) / 2. Integer
//! arithmetic alone. Curved surfaces everywhere: merging faces gains little and octrees find
//! no flat regions, while distance steps gain much in the empty space between the balls.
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
use crate::random::{hash, hash3};

#[cfg(test)]
mod tests;

/// The balls' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    spacing: i32,
    radius: i32,
    seed: u32,
    edits: u32,
}

/// One grid cell's ball: its centre, radius and material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ball {
    centre: [i32; 3],
    r: i32,
    material: u16,
}

impl Ball {
    /// Whether cell `c` is inside: the sum of the squares of its offsets at most `r * r`.
    fn holds(&self, c: [i32; 3]) -> bool {
        (0..3).map(|a| (c[a] - self.centre[a]).pow(2)).sum::<i32>() <= self.r * self.r
    }
}

impl Shape {
    /// The ball of grid cell `g`.
    fn ball(&self, g: [i32; 3]) -> Ball {
        let h = hash3(self.seed, g[0], g[1], g[2]);
        let r = 1 + (h % self.radius as u32) as i32;
        let room = (self.spacing - 2 * r) as u32;
        let o = |a: u32| r + (hash(h.wrapping_add(1 + a)) % room) as i32;
        let centre = [0, 1, 2].map(|a| g[a as usize] * self.spacing + o(a));
        Ball { centre, r, material: 1 + (hash(h.wrapping_add(4)) % 4) as u16 }
    }
}

impl Built for Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        // A ball of radius 1 needs three cells.
        let spacing = at(1, 3, 64);
        Shape {
            size: at(0, 1, 256),
            spacing,
            radius: at(2, 1, (spacing - 1) / 2),
            seed: values[3] as u32,
            edits: values[4].max(0.0) as u32,
        }
    }

    /// Every full cell, as changes: each ball's bounding box, within the cube.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        let n = (self.size + self.spacing - 1) / self.spacing;
        for g in (0..n * n * n).map(|i| [i / (n * n), i / n % n, i % n]) {
            let b = self.ball(g);
            let span = |a: usize| {
                (b.centre[a] - b.r).max(0)..=(b.centre[a] + b.r).min(self.size - 1)
            };
            for x in span(0) {
                for y in span(1) {
                    for z in span(2) {
                        if b.holds([x, y, z]) {
                            out.push(Change { cell: [x, y, z], material: b.material });
                        }
                    }
                }
            }
        }
        out
    }

    fn cube(&self) -> (i32, i32) {
        (0, self.size)
    }

    fn edits(&self) -> (u32, u32) {
        (self.seed, self.edits)
    }
}

impl Coloured for Shape {
    /// Four materials: clay, moss, slate, sand; then grey for every material after.
    const COLOURS: &'static [[f32; 3]] =
        &[[0.75, 0.45, 0.35], [0.4, 0.6, 0.35], [0.4, 0.45, 0.55], [0.85, 0.78, 0.55], [0.7; 3]];
}

impl Lighting for Shape {
    /// A pale sky; warm light from above, cool from below, the sides between.
    const LIGHTS: Lights =
        Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the cube, cells (1 to 256)"),
    ("spacing", 16.0, "edge of a grid cell holding one ball, cells (3 to 64)"),
    ("radius", 7.0, "largest radius of a ball, cells (1 to (spacing - 1) / 2)"),
    ("seed", 0.0, "which balls, and which edits"),
    ("edits", 0.0, "cells changed each value after the first"),
];

/// The balls as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "Spheres: balls on a jittered grid in a cube of `size` cells, one per grid cell of `spacing` cells, its radius 1 to `radius`, its centre (inside its grid cell) and one of four materials by a hash of the grid cell and `seed`. Curved surfaces everywhere: merging faces gains little and octrees find no flat regions, while distance steps gain much in the empty space between the balls. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Shape>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<materials::pictures::Value>(), materials::patterned::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
