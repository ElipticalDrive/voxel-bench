//! A small world for tests and first images, fed to an input node of world changes by the
//! program: a floor, pillars, a ball, an overhang. Its first value is the whole world as changes
//! from an empty one; after that, `edits` cells a value (none by default), a run of cells along
//! x or z set to materials 0-5 (dug or built), chosen by `seed` and the value's number.
use std::sync::Arc;

use super::{Change, Value, upload};

/// An integer hash.
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the floor, so no cell appears twice; heights 0 (the floor) to `s` - 2.
fn edits(s: i32, n: u32, seed: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    let (y, a, b) = (k(4 * f) % (s - 1), k(4 * f + 1) % s, k(4 * f + 2) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            Change { cell: [x as i32, y as i32, z as i32], material: (k(65536 * f + i + 3) % 6) as u16 }
        })
        .collect()
}

/// The whole world of floor edge `s`.
fn world(s: i32) -> Vec<Change> {
    let mut out = vec![];
    let mut set = |x, y, z, material| out.push(Change { cell: [x, y, z], material });
    for x in 0..s {
        for z in 0..s {
            set(x, 0, z, 1 + ((x / 4 + z / 4) % 2) as u16);
        }
    }
    for (px, pz) in [(s / 5, s / 5), (s - s / 5, s / 5), (s / 5, s - s / 5)] {
        for y in 1..s / 2 {
            set(px, y, pz, 3);
            set(px + 1, y, pz, 3);
        }
    }
    let (c, r) = ([s / 2, s / 4 + 1, s / 2], s / 5);
    for x in c[0] - r..=c[0] + r {
        for y in c[1] - r..=c[1] + r {
            for z in c[2] - r..=c[2] + r {
                let d = [x - c[0], y - c[1], z - c[2]];
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r {
                    set(x, y, z, 4);
                }
            }
        }
    }
    for x in s / 5..s - s / 5 {
        for z in s / 5..s / 5 + 2 {
            set(x, s / 2, z, 5);
        }
    }
    out
}

/// The settings, in the order [`crate::World::new`] is given their values.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 32.0, "edge of the floor, cells (at least 10)"),
    ("edits", 0.0, "cells changed each value after the first (at most size)"),
    ("seed", 0.0, "which edits"),
];

/// The test world, fed value by value.
fn feed(values: &[f64]) -> crate::Feed {
    let (size, n, seed) = ((values[0] as i32).max(10), values[1].max(0.0) as u32, values[2] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let changes = if f == 0 { world(size) } else { edits(size, n, seed, f) };
        f += 1;
        upload(&(Box::new(Arc::new(changes) as Value) as mr_core::Value))
    })
}

/// The test world as a world the program feeds an input node with.
pub fn world_of() -> crate::World {
    crate::World {
        ty: std::any::TypeId::of::<Value>(),
        doc: "A floor of size x size cells, three pillars, a ball and an overhang (materials 1-5); then `edits` cells a value.",
        settings: SETTINGS,
        new: feed,
    }
}
