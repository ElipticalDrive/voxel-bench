//! Known answers, derived by hand. A block of cells from `cell` of `extent` fills the interval
//! `cell .. cell + extent` along each axis; an axis-aligned ray of unit direction meets a plane
//! at `t = |plane - origin|` along that axis, and the hit's normal points back against the ray on
//! that axis. A cell is a closed box along every axis the ray moves on, half-open (`lo .. lo +
//! 1`) along one it does not; of cells met at equal t the first by (z, y, x).
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    ray_query::{self, Full, Hit},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn block(cell: [i32; 3], extent: [u32; 3], material: u16) -> Block {
    Block { cell, extent, material }
}

fn frame(set: Vec<Block>, asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> Frame {
    let set: blocks::Value = Arc::new(set);
    Frame { inputs: vec![given(set)], expect: vec![Some(ray_query::answers(asked))] }
}

pub fn answers() -> Vec<Known> {
    // The modes of its corner cases, as every walk reference decides them.
    let modes = ray_query::worked::answers(|cells| {
        let set: blocks::Value = Arc::new(cells.iter().map(|&(cell, material)| block(cell, [1; 3], material)).collect());
        given(set)
    });
    own().into_iter().chain(modes).collect()
}

/// The answers at the default of every case.
fn own() -> Vec<Known> {
    let hit = ray_query::axis_hit;
    vec![
        Known {
            name: "entered through the near side; from inside at 0; beside or too short a miss",
            at: vec![],
            // B1 cells [0,0,2] .. [1,0,3]: x 0..2, y 0..1, z 2..4 (material 1).
            frames: vec![frame(
                vec![block([0, 0, 2], [2, 1, 2], 1)],
                vec![
                    // From z = -1 along +z at x = 1.5: the plane z = 2 at t = 3, the cell [1,0,2].
                    (ray([1.5, 0.5, -1.0], [0.0, 0.0, 1.0]), 100.0, Some(hit(3.0, [1, 0, 2], [0, 0, -1], 1))),
                    // From z = 10 along -z at x = 0.5: the plane z = 4 at t = 6, the cell [0,0,3].
                    (ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]), 100.0, Some(hit(6.0, [0, 0, 3], [0, 0, 1], 1))),
                    // From x = -3 along +x at z = 3.5: the plane x = 0 at t = 3, the cell [0,0,3].
                    (ray([-3.0, 0.5, 3.5], [1.0, 0.0, 0.0]), 100.0, Some(hit(3.0, [0, 0, 3], [-1, 0, 0], 1))),
                    // From inside the cell [0,0,2]: hit at 0, no face entered.
                    (ray([0.5, 0.5, 2.5], [0.0, 0.0, 1.0]), 100.0, Some(hit(0.0, [0, 0, 2], [0, 0, 0], 1))),
                    // Beside the block (x = 5.5): a miss.
                    (ray([5.5, 0.5, -1.0], [0.0, 0.0, 1.0]), 100.0, None),
                    // The first ray asked only up to 2: the plane z = 2 is at 3, a miss.
                    (ray([1.5, 0.5, -1.0], [0.0, 0.0, 1.0]), 2.0, None),
                ],
            )],
        },
        Known {
            name: "along the plane between two cells of one block the cell holding it",
            at: vec![],
            // B2 cells [0,0,0] and [1,0,0] (material 2).
            frames: vec![frame(
                vec![block([0, 0, 0], [2, 1, 1], 2)],
                // From z = -1 along +z at x = 1: x does not change, so the cell holding x = 1
                // is [1,0,0] (x 1..2), entered through z = 0 at t = 1.
                vec![(ray([1.0, 0.5, -1.0], [0.0, 0.0, 1.0]), 100.0, Some(hit(1.0, [1, 0, 0], [0, 0, -1], 2)))],
            )],
        },
        Known {
            name: "two blocks met at once: the lesser cell, whatever their order; a block removed",
            at: vec![],
            // A cell [0,0,0] (material 1), B cell [1,0,0] (material 3), B listed first. The
            // ray from (0.5, 0.5, -1) along (0.5, 0, 1) is at (1, 0.5, 0) at t = 1: A's
            // slabs x -1..1 and z 1..2 overlap at t = 1 alone, entered across z (its x slab
            // began before 0); B's x 1..3 and z 1..2 from t = 1, entered across x (of axes
            // entered at once the first, x before z).
            frames: vec![
                frame(
                    vec![block([1, 0, 0], [1, 1, 1], 3), block([0, 0, 0], [1, 1, 1], 1)],
                    // Both at t = 1: A, the lesser by (z, y, x).
                    vec![(ray([0.5, 0.5, -1.0], [0.5, 0.0, 1.0]), 100.0, Some(hit(1.0, [0, 0, 0], [0, 0, -1], 1)))],
                ),
                frame(
                    vec![block([1, 0, 0], [1, 1, 1], 3)],
                    // A gone: B, entered across x.
                    vec![(ray([0.5, 0.5, -1.0], [0.5, 0.0, 1.0]), 100.0, Some(hit(1.0, [1, 0, 0], [-1, 0, 0], 3)))],
                ),
            ],
        },
    ]
}
