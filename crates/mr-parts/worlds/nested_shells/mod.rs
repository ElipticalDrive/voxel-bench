//! A world for stress tests: nested shells. `shells` concentric hollow spheres, each the shell
//! world's sphere (`thickness` cells thick, centred on cell (8, 8, 8)), evenly spaced out to
//! `radius`, with at least one empty cell between two. Each shell has `windows` round windows
//! `window` cells across, cut along directions from the centre: every shell takes its windows
//! from one pool of 2 x `windows` directions chosen by `seed`, so some windows of different
//! shells line up and a line of sight passes several walls through them, while most rays cross
//! many thin walls: hard for coarse skipping and for early stops, easy for neither.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::random::hash;
use crate::sphere::{edits, Sphere, CENTRE};
use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};

#[cfg(test)]
mod tests;

/// The share `h`'s low 16 bits stand for, in [0, 1).
fn share(h: u32) -> f64 {
    f64::from(h & 0xffff) / 65536.0
}

/// A hash of `seed` and two integers.
fn hash2(seed: u32, a: u32, b: u32) -> u32 {
    hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ a).wrapping_add(b))
}

/// The nested shells' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// The distance from one shell's outer radius to the next one's.
    spacing: i32,
    shells: i32,
    thickness: i32,
    windows: u32,
    /// Across a window, cells.
    window: f64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let radius = (values[0] as i32).max(4);
        let thickness = (values[2] as i32).clamp(1, radius / 2);
        let shells = (values[1] as i32).clamp(1, radius / (thickness + 1));
        let spacing = radius / shells;
        let windows = (values[3].max(0.0) as u32).min(32);
        let window = if values[4].is_nan() { 0.0 } else { values[4].clamp(0.0, spacing as f64) };
        Shape { spacing, shells, thickness, windows, window }
    }

    /// Shell `k` (0 the innermost) as the shell world's sphere.
    fn shell(&self, k: i32) -> Sphere {
        Sphere { radius: self.spacing * (k + 1), thickness: self.thickness }
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        self.shell(self.shells - 1).cube()
    }

    /// The pool of window directions under `seed`: 2 x `windows` unit vectors, uniform over the
    /// sphere.
    fn pool(&self, seed: u32) -> Vec<[f64; 3]> {
        (0..2 * self.windows)
            .map(|j| {
                let z = 2.0 * share(hash2(seed, j, 0xd1)) - 1.0;
                let phi = share(hash2(seed, j, 0xd2)) * std::f64::consts::TAU;
                let r = (1.0 - z * z).sqrt();
                [r * phi.cos(), r * phi.sin(), z]
            })
            .collect()
    }

    /// The pool's directions shell `k` cuts its windows along under `seed`: `windows` of them,
    /// by `seed` and `k`.
    fn windows_of(&self, k: i32, seed: u32) -> Vec<usize> {
        let mut order: Vec<usize> = (0..2 * self.windows as usize).collect();
        order.sort_by_key(|&j| hash2(seed ^ 0x51de, k as u32, j as u32));
        order.truncate(self.windows as usize);
        order
    }

    /// Whether cell `c` lies in the window along direction `u`: on its side of the centre and
    /// at most half a window from the line through the centre along `u`.
    fn in_window(&self, c: [i32; 3], u: [f64; 3]) -> bool {
        let d = c.map(|a| f64::from(a - CENTRE));
        let along: f64 = (0..3).map(|i| d[i] * u[i]).sum();
        let off = d.iter().map(|a| a * a).sum::<f64>() - along * along;
        along > 0.0 && 4.0 * off <= self.window * self.window
    }

    /// The material of shell `k`: 1 to 5, inside out, again from 1 past 5.
    fn material(k: i32) -> u16 {
        1 + (k % 5) as u16
    }

    /// Every shell's cells outside its windows, each once.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let pool = self.pool(seed);
        let cut: Vec<Vec<[f64; 3]>> =
            (0..self.shells).map(|k| self.windows_of(k, seed).iter().map(|&j| pool[j]).collect()).collect();
        let (lo, s) = self.cube();
        let mut out = vec![];
        for x in lo..lo + s {
            for y in lo..lo + s {
                for z in lo..lo + s {
                    let c = [x, y, z];
                    let Some(k) = (0..self.shells).find(|&k| self.shell(k).holds(c)) else { continue };
                    if !cut[k as usize].iter().any(|&u| self.in_window(c, u)) {
                        out.push(Change { cell: c, material: Shape::material(k) });
                    }
                }
            }
        }
        out
    }
}

/// The colours of materials 1 to 5 (the shells inside out: amber, terracotta, mauve, slate
/// blue, pale sky), then grey for every material after them.
const COLOURS: [[f32; 3]; 6] = [
    [0.9, 0.62, 0.25],
    [0.78, 0.42, 0.3],
    [0.6, 0.42, 0.55],
    [0.38, 0.46, 0.68],
    [0.6, 0.72, 0.82],
    [0.7, 0.7, 0.7],
];

/// A deep evening sky; light mostly from above, warm sides.
const LIGHTS: Lights = Lights { sky: [0.25, 0.3, 0.5], sides: [0.75, 0.65, 1.0, 0.3, 0.7, 0.6] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("radius", 40.0, "the outermost shell's radius at most, cells (at least 4)"),
    ("shells", 5.0, "how many shells (1 to radius / (thickness + 1))"),
    ("thickness", 1.0, "cells through each shell (1 to radius / 2)"),
    ("windows", 12.0, "windows cut in each shell (0 to 32)"),
    ("window", 6.0, "across a window, cells (0 to radius / shells)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "the windows' directions, which shell cuts which, and which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole(seed) } else {
            edits(lo, s, edited, seed, f).into_iter().map(|(cell, material)| Change { cell, material }).collect()
        };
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

/// The nested shells as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Nested shells: `shells` hollow spheres thickness thick, evenly spaced out to radius and centred on cell (8, 8, 8) (materials 1-5 inside out), each with `windows` round windows `window` cells across along directions shared between shells by seed, so some line up; then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
