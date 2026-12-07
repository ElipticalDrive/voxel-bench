//! A world for stress tests: lakes, a height field of hills with standing water. A ground of
//! `size` by `size` columns, each full of ground (material 1) from y 0 up to its height, 1 to
//! `relief`: hills of hashed values on a lattice `hill` cells apart (and half that apart at half
//! the weight), smoothed between lattice points; integer arithmetic alone. Every column lower
//! than `level` is filled from its ground up to `level` with water (material 2): one flat surface
//! across the whole world (`level` 0 or 1: none, the dry hills). The world says only which cells
//! hold which material, not what a material is. One large flat surface of a second material
//! meeting sloped ground along a long ragged shoreline (merging: one huge face with a ragged
//! edge; later the test bed for media and refraction at a flat surface), columns of two
//! materials.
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

/// The lakes' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    relief: i32,
    hill: i32,
    level: i32,
    seed: u32,
}

/// The ground's material and the water's.
const GROUND: u16 = 1;
const WATER: u16 = 2;

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        Shape {
            size: at(0, 1, 512),
            relief: at(1, 1, 128),
            hill: at(2, 2, 256),
            level: at(3, 0, 129),
            seed: values[4] as u32,
        }
    }

    /// One octave at column (`x`, `z`): hashed values 0 to 65535 at the lattice points `p` cells
    /// apart, blended by smoothstep in units of `p`³; the result in units of 65536 · `p`⁶.
    fn octave(&self, x: i32, z: i32, p: i32, salt: i32) -> i128 {
        let (i, j) = (x.div_euclid(p), z.div_euclid(p));
        let (fx, fz) = (i128::from(x.rem_euclid(p)), i128::from(z.rem_euclid(p)));
        let at = |a: i32, b: i32| i128::from(hash3(self.seed, a, b, salt) & 0xffff);
        let (p, whole) = (i128::from(p), i128::from(p).pow(3));
        let s = |t: i128| t * t * (3 * p - 2 * t);
        let (u, v) = (s(fx), s(fz));
        let lo = at(i, j) * (whole - u) + at(i + 1, j) * u;
        let hi = at(i, j + 1) * (whole - u) + at(i + 1, j + 1) * u;
        lo * (whole - v) + hi * v
    }

    /// The height of the ground at column (`x`, `z`), 1 to `relief`: its cells are y 0 to one
    /// less. The coarse octave twice, the fine one (half the lattice, at least 2) once, over 3.
    fn height(&self, x: i32, z: i32) -> i32 {
        let fine = (self.hill / 2).max(2);
        let (pc, pf) = (i128::from(self.hill).pow(6), i128::from(fine).pow(6));
        // Both octaves on one scale: 65536 · pc · pf · 3.
        let sum = 2 * self.octave(x, z, self.hill, 0) * pf + self.octave(x, z, fine, 1) * pc;
        let scale = 65536 * pc * pf * 3;
        1 + (i128::from(self.relief - 1) * sum / scale) as i32
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for z in 0..self.size {
                let h = self.height(x, z);
                for y in 0..h.max(self.level) {
                    let material = if y < h { GROUND } else { WATER };
                    out.push(Change { cell: [x, y, z], material });
                }
            }
        }
        out
    }

    /// The edge of the cube that holds the block, for the edits.
    fn cube(&self) -> (i32, i32) {
        (0, self.size.max(self.relief).max(self.level))
    }
}

/// The ground's colour, the water's, then grey for every material after them.
const COLOURS: [[f32; 3]; 3] = [[0.5, 0.6, 0.35], [0.25, 0.4, 0.7], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 96.0, "edge of the square ground, cells (1 to 512)"),
    ("relief", 24.0, "height of the highest ground, cells (1 to 128)"),
    ("hill", 24.0, "cells between the hills' lattice points (2 to 256)"),
    ("level", 10.0, "columns lower than this are water up to it, 0 or 1 none (0 to 129)"),
    ("seed", 0.0, "which hills and which edits"),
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
            .flat_map(|c: &Change| {
                [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]
            })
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

/// The lakes as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Lakes, a height field of hills with standing water: a ground of `size` by `size` columns 1 to `relief` high (material 1), hills of hashed values on a lattice `hill` cells apart and half that at half the weight, smoothed between (integer arithmetic alone); every column lower than `level` filled from its ground up to `level` with water (material 2), one flat surface across the world (`level` 0 or 1 = none, the dry hills). Stresses one large flat surface of a second material meeting sloped ground along a long ragged shoreline (merging: one huge face with a ragged edge; later the test bed for media and refraction at a flat surface) and columns of two materials. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
