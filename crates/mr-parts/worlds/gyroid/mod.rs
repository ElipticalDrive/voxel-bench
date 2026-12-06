//! A world for stress tests: a gyroid wall. A cube of `extent` cells; a cell is full where the
//! triply periodic surface function `sin x cos y + sin y cos z + sin z cos x` of its centre,
//! with a period of `period` cells on each axis, is under `thickness` in absolute value. A
//! curved wall with no axis-aligned face and no large empty or full box anywhere: the hard case
//! for runs, greedy boxes and trees (surface everywhere), easy for nothing. The two sides of the
//! wall (the function below zero or above) are different materials.
//! Membership is integer arithmetic alone, the same on every machine: the phase is a whole
//! number of 4096ths of a turn, the sine Bhaskara's rational approximation
//! `16 u (1 - u) / (5 - 4 u (1 - u))` of a half turn `u` in 16.16 fixed point (at most 0.0017
//! from the sine); the function's sum then differs from the formula by under `BOUND`.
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

#[cfg(test)]
mod tests;

/// The materials: the wall's side where the function is below zero, and where it is not.
const INSIDE: u16 = 1;
const OUTSIDE: u16 = 2;

/// Phase steps in a turn, and the fixed point's one (2^16).
const TURN: i64 = 4096;
const ONE: i64 = 1 << 16;

/// The most the integer function differs from the formula's, in the function's units: three
/// products of two sines, each at most 2 · 0.0017 off by the sine and 2 · 0.0016 by the phase's
/// rounding to a 4096th of a turn, and 2^-14 of fixed point rounding, rounded up.
#[cfg(test)]
const BOUND: f64 = 0.03;

/// The sine of phase `p` (4096ths of a turn, any integer) in 16.16 fixed point.
fn sin(p: i64) -> i64 {
    let p = p.rem_euclid(TURN);
    let (half, q) = (p / (TURN / 2), p % (TURN / 2));
    let a = q * (TURN / 2 - q);
    let s = ((16 * a) << 16) / ((5 << 22) - 4 * a);
    if half == 0 { s } else { -s }
}

/// The cosine of phase `p`.
fn cos(p: i64) -> i64 {
    sin(p + TURN / 4)
}

/// The gyroid's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    period: i32,
    /// The thickness in units of 2^-32 of the function.
    thickness: i64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(8);
        let period = (values[1] as i32).clamp(4, 4 * extent);
        let thickness = if values[2].is_nan() { 0.0 } else { values[2].clamp(0.0, 2.0) };
        Shape { extent, period, thickness: (thickness * (ONE * ONE) as f64) as i64 }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The phase of cell coordinate `c`'s centre.
    fn phase(&self, c: i32) -> i64 {
        (2 * i64::from(c) + 1) * (TURN / 2) / i64::from(self.period)
    }

    /// The function at cell `c`'s centre, in units of 2^-32.
    fn value(&self, c: [i32; 3]) -> i64 {
        let [x, y, z] = c.map(|c| self.phase(c));
        sin(x) * cos(y) + sin(y) * cos(z) + sin(z) * cos(x)
    }

    /// The material of cell `c`: 0 (empty) or the side of the wall it is on.
    fn material(&self, c: [i32; 3]) -> u16 {
        let v = self.value(c);
        if v.abs() >= self.thickness { 0 } else if v < 0 { INSIDE } else { OUTSIDE }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let e = self.extent;
        let mut out = vec![];
        for x in 0..e {
            for y in 0..e {
                for z in 0..e {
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
}

/// The colours of materials 1 and 2, then grey for every material after them.
const COLOURS: [[f32; 3]; 3] = [[0.8, 0.45, 0.25], [0.3, 0.55, 0.75], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 64.0, "edge of the cube, cells (at least 8)"),
    ("period", 16.0, "cells to one repeat of the surface on each axis (4 to 4 · extent: at 4 the wall is a cell or two thick, at the top one part of it fills the cube)"),
    ("thickness", 0.35, "a cell is full where the function is under this in absolute value (0 to 2: empty at 0, full from 1.5)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "which edits (the gyroid itself is not random)"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole() } else { edits(lo, s, edited, seed, f) };
        f += 1;
        changes.iter().flat_map(|c| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]).collect()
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

/// The gyroid as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "A gyroid wall: cells full where |sin x cos y + sin y cos z + sin z cos x| of the cell's centre is under `thickness`, `period` cells to a repeat, by integer arithmetic alone (the same on every machine); then `edits` cells a value. A curved wall with no axis-aligned face and no large empty or full box anywhere: the hard case for runs, greedy boxes and trees (surface everywhere), easy for nothing. Colours (a material for each side of the wall), a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
