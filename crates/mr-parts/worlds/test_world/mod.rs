//! A small world for tests and first images, fed by the program to input nodes of the types it
//! offers: a floor, pillars, a ball, an overhang. Its world changes: first the whole world as
//! changes from an empty one; after that, `edits` cells a value (none by default), a run of cells
//! along x or z set to materials 0-5 (dug or built), chosen by `seed` and the value's number. How
//! it ideally looks, the same every value: the colours of its materials and its lights and sky.

use mr_core::KnobDecl;

use crate::setting;
use crate::random::hash;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{Coloured},
    the_world::geometry::Change,
};

/// Value `f`'s edits (`f` >= 1): `n` cells (at most `s`) in a run along x (odd values) or z,
/// wrapping within the floor, so no cell appears twice; heights 0 (the floor) to `s` - 2.
fn edits(s: i32, n: u32, seed: u32, f: u32) -> Vec<Change> {
    let s = s as u32;
    let k = |x: u32| hash(seed.wrapping_mul(0x9e37_79b9).wrapping_add(x));
    // Wrapping: a long stream of values goes past what the products hold.
    let (y, a, b) = (k(f.wrapping_mul(4)) % (s - 1), k(f.wrapping_mul(4).wrapping_add(1)) % s, k(f.wrapping_mul(4).wrapping_add(2)) % s);
    (0..n.min(s))
        .map(|i| {
            let along = (b + i) % s;
            let (x, z) = if f % 2 == 1 { (along, a) } else { (a, along) };
            Change { cell: [x as i32, y as i32, z as i32], material: (k(f.wrapping_mul(65536).wrapping_add(i + 3)) % 6) as u16 }
        })
        .collect()
}

/// The whole world of floor edge `s`.
fn whole(s: i32) -> Vec<Change> {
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

/// How the test world looks.
struct Look;

impl Coloured for Look {
    /// The colours of materials 1 to 5 (grass, darker grass, stone, the ball's red, blue), then
    /// grey for every material after them.
    const COLOURS: &'static [[f32; 3]] = &[
        [0.45, 0.6, 0.3], [0.35, 0.5, 0.25], [0.6, 0.55, 0.5],
        [0.8, 0.3, 0.25], [0.3, 0.4, 0.75], [0.7, 0.7, 0.7],
    ];
}

impl Lighting for Look {
    /// A pale blue sky; full light from above, little from below, less along z than along x.
    const LIGHTS: Lights =
        Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.8, 1.0, 0.45, 0.65, 0.65] };
}

/// The settings, in the order a feed is given their values.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 32.0, (10.0, 256.0), "edge of the floor, cells (at least 10)"),
    setting::edits("cells changed each value after the first (at most size)"),
    setting::seed("which edits"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (size, n, seed) = ((values[0] as i32).max(10), values[1].max(0.0) as u32, values[2] as u32);
    let mut f = 0u32;
    Box::new(move || {
        let changes = if f == 0 { whole(size) } else { edits(size, n, seed, f) };
        f += 1;
        changes.iter().flat_map(|c| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]).collect()
    })
}

/// The test world as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Look>(
        "A floor of size x size cells, three pillars, a ball and an overhang (materials 1-5); then `edits` cells a value. Colours, a sky and side lights.",
        SETTINGS,
    )
}

use crate::edges::the_world::lighting::media::Medium;

impl crate::edges::the_world::Own for Look {
    const GEOMETRY: crate::NewFeed = changes;
    /// A thin haze filling all of space, so a structure showing media shows some; and a ground fog
    /// thinning with height (0.05 at height 1, halving over 2 going up), so it shows one of
    /// each shape the description composes.
    const MEDIA: &'static [Medium] =
        &[Medium::everywhere(0.02), Medium { halving: 2.0, base: 1.0, ..Medium::everywhere(0.05) }];
}
