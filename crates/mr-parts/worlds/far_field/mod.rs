//! A world for stress tests: the sparse far field. A few small solid balls, `count` of them of
//! `size` cells across, far apart in a cube of `extent` cells: the cube is cut into bins (the
//! least number per axis whose cube holds `count`), `count` of them chosen by `seed` hold a ball
//! each, placed in it by `seed` and never touching its neighbours'. A ray crosses huge empty
//! volumes and mostly misses: skipping empty space by large cubes decides the walk's work.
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

#[cfg(test)]
mod tests;

/// An integer hash.
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// The far field's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    count: i32,
    size: i32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let (extent, count) = ((values[0] as i32).max(8), (values[1] as i32).clamp(1, 64));
        let s = Shape { extent, count, size: 1 };
        Shape { size: (values[2] as i32).clamp(1, s.bin() - 1), ..s }
    }

    /// The bins along each axis: the least number whose cube holds `count` (at most 4).
    fn bins(&self) -> i32 {
        (1..).find(|n| n * n * n >= self.count).unwrap()
    }

    /// A bin's edge, cells (at least 2, as `extent` is at least 8 and the bins at most 4).
    fn bin(&self) -> i32 {
        self.extent / self.bins()
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// The least corner of each ball's box (edge `size`) and its material, under `seed`: the
    /// bins sorted by a hash of the seed, the first `count` of them; in each, the box at an
    /// offset leaving at least the bin's last cell on each axis empty.
    fn balls(&self, seed: u32) -> Vec<([i32; 3], u16)> {
        let (n, bin) = (self.bins(), self.bin());
        let k = |x: u32| hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ 0x51ed_270b).wrapping_add(x));
        let mut order: Vec<i32> = (0..n * n * n).collect();
        order.sort_by_key(|&b| (k(b as u32), b));
        order.truncate(self.count as usize);
        order.sort();
        let room = (bin - self.size) as u32;
        let ball = |(i, &b): (usize, &i32)| {
            let at = |a: u32| (k(1024 + 3 * b as u32 + a) % room) as i32;
            let corner = [b % n * bin + at(0), b / n % n * bin + at(1), b / (n * n) * bin + at(2)];
            (corner, 1 + (i % 5) as u16)
        };
        order.iter().enumerate().map(ball).collect()
    }

    /// Whether cell `d` of a ball's box (offsets 0 to `size` - 1) is in the ball: its centre
    /// within `size` / 2 of the box's centre.
    fn holds(&self, d: [i32; 3]) -> bool {
        d.iter().map(|&a| (2 * a + 1 - self.size).pow(2)).sum::<i32>() <= self.size * self.size
    }

    /// Every ball.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let s = self.size;
        let mut out = vec![];
        for (c, material) in self.balls(seed) {
            for x in 0..s {
                for y in 0..s {
                    for z in (0..s).filter(|&z| self.holds([x, y, z])) {
                        out.push(Change { cell: [c[0] + x, c[1] + y, c[2] + z], material });
                    }
                }
            }
        }
        out
    }
}

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the cube of edge `s` from `lo` on each axis, so no cell appears twice.
fn edits(lo: i32, s: i32, n: u32, seed: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let (y, a, b) = (k(f.wrapping_mul(4)) % s, k(f.wrapping_mul(4).wrapping_add(1)) % s, k(f.wrapping_mul(4).wrapping_add(2)) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            Change { cell, material: (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16 }
        })
        .collect()
}

/// The colours of materials 1 to 5 (grass, darker grass, stone, red, blue), then grey for every
/// material after them.
const COLOURS: [[f32; 3]; 6] = [[0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5], [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7]];

/// A pale blue sky; full light from above, little from below, less along z than along x.
const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 128.0, "edge of the cube, cells (at least 8)"),
    ("count", 12.0, "balls (1 to 64)"),
    ("size", 6.0, "cells across a ball (1 to extent / bins - 1, bins the cube root of count rounded up)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "where the balls are and which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let n = SETTINGS.len();
    let (shape, edited, seed) = (Shape::of(values), values[n - 2].max(0.0) as u32, values[n - 1] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole(seed) } else { edits(lo, s, edited, seed, f) };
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

/// The far field as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "The sparse far field: count solid balls size cells across, far apart in a cube of extent cells (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
