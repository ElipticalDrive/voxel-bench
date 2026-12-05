//! A world for stress tests: islands in a void. A cube of `extent` cells, empty but for
//! `islands` small dense islands floating at places and heights chosen by `seed`, and thin
//! bridges between some of them. The cube's floor is cut into a grid of squares (the least
//! number a side whose square holds `islands`), `islands` of them chosen by `seed` hold an
//! island each, placed in it by `seed` and never touching another square. An island is a ball
//! `small` to `large` cells in radius, its top cut flat a third of its radius above its centre
//! (grass on top, earth under it, stone below); `roughness` takes from 0 to half its radius off
//! its surface, cell by cell by `seed`. A `bridges` share of the pairs of islands in squares
//! side by side are joined by a bridge, a line of planks one or two cells thick from one's top
//! to the other's. Rays cross long empty runs, then small dense clusters and thin occluders.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::{any::TypeId, collections::HashSet};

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

/// A hash of `seed` and three integers.
fn hash3(seed: u32, a: i32, b: i32, c: i32) -> u32 {
    hash(hash(hash(seed.wrapping_mul(0x9e37_79b9) ^ a as u32).wrapping_add(b as u32)) ^ c as u32)
}

/// The share `h`'s low 16 bits stand for, in [0, 1).
fn share(h: u32) -> f64 {
    f64::from(h & 0xffff) / 65536.0
}

/// The share of a setting's value, 0 if it is not a number, held to 0 to 1.
fn share_of(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// The materials: grass on an island's top, earth under it, stone below, planks of bridges.
const GRASS: u16 = 1;
const EARTH: u16 = 2;
const STONE: u16 = 3;
const PLANKS: u16 = 4;

/// One island: its square of the grid, its centre and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Island {
    square: [i32; 2],
    centre: [i32; 3],
    r: i32,
}

impl Island {
    /// How far above its centre its top is cut, cells.
    fn top(&self) -> i32 {
        self.r / 3
    }

    /// The middle of its top, where its bridges start.
    fn deck(&self) -> [i32; 3] {
        [self.centre[0], self.centre[1] + self.top(), self.centre[2]]
    }

    /// The square of `d`'s distance from its centre.
    fn d2(&self, c: [i32; 3]) -> i32 {
        (0..3).map(|a| (c[a] - self.centre[a]).pow(2)).sum()
    }

    /// Whether cell `c` lies in the ball of radius `r` around its centre, cut at its top.
    fn within(&self, c: [i32; 3], r: f64) -> bool {
        c[1] - self.centre[1] <= self.top() && f64::from(self.d2(c)) <= r * (r + 1.0)
    }
}

/// A bridge between islands `a` and `b` (indices into the islands), `thick` cells thick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bridge {
    a: usize,
    b: usize,
    thick: i32,
}

/// The islands' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    extent: i32,
    islands: i32,
    small: i32,
    large: i32,
    bridges: f64,
    roughness: f64,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let extent = (values[0] as i32).max(16);
        let most = (extent / 5).pow(2).min(64);
        let islands = (values[1] as i32).clamp(1, most);
        let s = Shape { extent, islands, small: 1, large: 1, bridges: 0.0, roughness: 0.0 };
        let large = (values[3] as i32).clamp(1, ((s.square() - 3) / 2).max(1));
        let small = (values[2] as i32).clamp(1, large);
        Shape { large, small, bridges: share_of(values[4]), roughness: share_of(values[5]), ..s }
    }

    /// The squares along each side: the least number whose square holds `islands`.
    fn squares(&self) -> i32 {
        (1..).find(|n| n * n >= self.islands).unwrap()
    }

    /// A square's edge, cells (at least 5, so an island of radius 1 keeps a cell from its
    /// edges).
    fn square(&self) -> i32 {
        self.extent / self.squares()
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.extent)
    }

    /// Its islands under `seed`: `islands` squares of the grid chosen by `seed`, an island in
    /// each, its ball and its top inside the cube and a cell from its square's edges.
    fn islands(&self, seed: u32) -> Vec<Island> {
        let (n, q, e) = (self.squares(), self.square(), self.extent);
        let mut squares: Vec<[i32; 2]> = (0..n).flat_map(|i| (0..n).map(move |j| [i, j])).collect();
        squares.sort_by_key(|&[i, j]| (hash3(seed, i, j, 0x15a1), i, j));
        squares.truncate(self.islands as usize);
        squares.sort();
        let pick = |h: u32, lo: i32, hi: i32| lo + (h % (hi - lo + 1) as u32) as i32;
        squares
            .into_iter()
            .map(|square| {
                let h = hash3(seed, square[0], square[1], 0x2b7e);
                let r = pick(h, self.small, self.large);
                let at = |i: i32, h: u32| pick(h, i * q + 1 + r, i * q + q - 2 - r);
                let y = pick(hash(h ^ 0x5151), r, e - 1 - r / 3);
                Island { square, centre: [at(square[0], hash(h)), y, at(square[1], hash(hash(h)))], r }
            })
            .collect()
    }

    /// Whether cell `c` belongs to island `i` under `seed`: inside its ball, whose radius
    /// `roughness` shortens at each cell by a share from 0 to a half.
    fn holds(&self, i: &Island, c: [i32; 3], seed: u32) -> bool {
        let cut = self.roughness * 0.5 * share(hash3(seed ^ 0x7a5d, c[0], c[1], c[2]));
        i.within(c, f64::from(i.r) * (1.0 - cut))
    }

    /// The cells of island `i` under `seed`, with their materials.
    fn island_cells(&self, i: &Island, seed: u32) -> Vec<Change> {
        let (r, [x, y, z]) = (i.r, i.centre);
        let mut out = vec![];
        for cx in x - r..=x + r {
            for cy in y - r..=y + i.top() {
                for cz in z - r..=z + r {
                    let c = [cx, cy, cz];
                    if self.holds(i, c, seed) {
                        let material = if !self.holds(i, [cx, cy + 1, cz], seed) {
                            GRASS
                        } else if cy >= y - 1 {
                            EARTH
                        } else {
                            STONE
                        };
                        out.push(Change { cell: c, material });
                    }
                }
            }
        }
        out
    }

    /// The pairs of its islands whose squares are side by side along x or z: those a bridge
    /// may join (the bridge then stays over their two squares).
    fn pairs(islands: &[Island]) -> Vec<(usize, usize)> {
        let mut out = vec![];
        for (a, i) in islands.iter().enumerate() {
            for (b, j) in islands.iter().enumerate().skip(a + 1) {
                let [di, dj] = [j.square[0] - i.square[0], j.square[1] - i.square[1]];
                if di.abs() + dj.abs() == 1 {
                    out.push((a, b));
                }
            }
        }
        out
    }

    /// Its bridges under `seed`: of the pairs a bridge may join, those whose hash falls
    /// below the `bridges` share, each one or two cells thick by `seed`.
    fn bridges(&self, islands: &[Island], seed: u32) -> Vec<Bridge> {
        Shape::pairs(islands)
            .into_iter()
            .filter_map(|(a, b)| {
                let [i, j] = [islands[a].square, islands[b].square];
                let h = hash3(seed ^ 0xb81d, i[0] * 64 + i[1], j[0] * 64 + j[1], 0);
                (share(h) < self.bridges).then_some(Bridge { a, b, thick: 1 + (h >> 16) as i32 % 2 })
            })
            .collect()
    }

    /// The cells of a bridge from deck `p` to deck `q`, `thick` thick: a cell a step along the
    /// axis they differ most on, the others rounded, and with `thick` 2 the cell under each.
    fn bridge_cells(p: [i32; 3], q: [i32; 3], thick: i32) -> impl Iterator<Item = [i32; 3]> {
        let steps = (0..3).map(|a| (q[a] - p[a]).abs()).max().unwrap().max(1);
        (0..=steps).flat_map(move |k| {
            let t = f64::from(k) / f64::from(steps);
            let c: [i32; 3] = std::array::from_fn(|a| p[a] + (f64::from(q[a] - p[a]) * t).round() as i32);
            (0..thick).map(move |d| [c[0], c[1] - d, c[2]])
        })
    }

    /// Every island, then every bridge's planks in cells nothing else fills; each cell once.
    fn whole(&self, seed: u32) -> Vec<Change> {
        let islands = self.islands(seed);
        let mut out: Vec<Change> = islands.iter().flat_map(|i| self.island_cells(i, seed)).collect();
        let mut filled: HashSet<[i32; 3]> = out.iter().map(|c| c.cell).collect();
        for b in self.bridges(&islands, seed) {
            for c in Shape::bridge_cells(islands[b.a].deck(), islands[b.b].deck(), b.thick) {
                if filled.insert(c) {
                    out.push(Change { cell: c, material: PLANKS });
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
    let at = |i: u32| k(f.wrapping_mul(4).wrapping_add(i)) % s;
    let (y, a, b) = (at(0), at(1), at(2));
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            let cell = [x as i32 + lo, y as i32 + lo, z as i32 + lo];
            Change { cell, material: (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16 }
        })
        .collect()
}

/// The colours of materials 1 to 4 (grass, earth, stone, planks), then grey for every
/// material after them.
const COLOURS: [[f32; 3]; 5] =
    [[0.38, 0.62, 0.25], [0.45, 0.32, 0.2], [0.5, 0.5, 0.55], [0.62, 0.45, 0.26], [0.7, 0.7, 0.7]];

/// A pale evening sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.7, 0.85], sides: [0.7, 0.6, 1.0, 0.45, 0.65, 0.75] };

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("extent", 96.0, "edge of the cube, cells (at least 16)"),
    ("islands", 12.0, "islands (1 to 64 and to (extent / 5)^2)"),
    ("small", 3.0, "the least radius of an island, cells (1 to large)"),
    ("large", 7.0, "the largest radius of an island, cells (1 to (extent / squares - 3) / 2, squares the least number whose square holds islands)"),
    ("bridges", 0.6, "share of the pairs of islands side by side joined by a bridge (0 to 1)"),
    ("roughness", 0.5, "how much of its radius an island's surface loses at most, as a share of a half (0 to 1)"),
    ("edits", 4.0, "cells changed each value after the first"),
    ("seed", 0.0, "where the islands float, their sizes, their surface, which are joined and which edits"),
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

/// The islands as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Islands in a void: `islands` small dense islands (balls small to large in radius, cut flat on top, their surface as rough as `roughness` asks: grass, earth, stone) floating far apart at places and heights by seed, a `bridges` share of neighbouring pairs joined by planks one or two cells thick (materials 1-4); then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
