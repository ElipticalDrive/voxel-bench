//! Known answers, derived by hand.
use std::sync::Arc;

use crate::edges::the_world::geometry::{self, Change};
use crate::edges::triangles::{self, Triangle};
use mr_core::known::{Expect, Frame, Known, given};

fn tri(corners: [[f32; 3]; 3], material: u16) -> Triangle {
    Triangle { corners, material, parts: triangles::none() }
}

fn frame(tris: Vec<Triangle>, changes: Vec<([i32; 3], u16)>) -> Frame {
    let tris: triangles::Value = tris.into();
    let want: Vec<Change> = changes.into_iter().map(Change::from).collect();
    Frame { inputs: vec![given(tris)], expect: vec![Some(Expect::stored::<geometry::Value>(Arc::new(want)))] }
}

/// The 26 cells of the triangle of [`flat`], each set to `material`, by (z, y, x): it lies in
/// the plane y = 1, so in the layers 0 and 1, and over x, z >= 0, x + z <= 2 it touches the
/// columns x, z in -1..=2 with x + z <= 2.
fn covered(material: u16) -> Vec<([i32; 3], u16)> {
    let mut cells = vec![];
    for z in -1..=2 {
        for y in 0..=1 {
            for x in -1..=2.min(2 - z) {
                cells.push(([x, y, z], material));
            }
        }
    }
    cells
}

fn flat() -> Triangle {
    tri([[0.0, 1.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 2.0]], 1)
}

pub fn answers() -> Vec<Known> {
    // Within the cell (0, 0, 0), and from it into (1, 0, 0).
    let one = tri([[0.25, 0.5, 0.25], [0.75, 0.5, 0.25], [0.25, 0.5, 0.75]], 1);
    let two = tri([[0.5, 0.5, 0.25], [1.5, 0.5, 0.25], [0.5, 0.5, 0.75]], 2);
    // Its long side on x + y = 1.75: the cell (1, 1, 0) of its bounds, from x + y = 2, is not met.
    let slanted = tri([[0.5, 0.5, 0.5], [1.25, 0.5, 0.5], [0.5, 1.25, 0.5]], 3);
    // Three corners on one line.
    let thin = tri([[0.5, 0.5, 0.5], [1.5, 1.5, 0.5], [2.5, 2.5, 0.5]], 4);
    vec![
        Known {
            name: "a flat triangle on a cell side, gone, back and unchanged",
            at: vec![],
            frames: vec![
                frame(vec![flat()], covered(1)),
                frame(vec![], covered(0)),
                frame(vec![flat()], covered(1)),
                frame(vec![flat()], vec![]),
            ],
        },
        Known {
            name: "overlapping triangles, the first listed counts",
            at: vec![],
            frames: vec![
                frame(vec![one, two], vec![([0, 0, 0], 1), ([1, 0, 0], 2)]),
                frame(vec![two, one], vec![([0, 0, 0], 2)]),
                frame(vec![one], vec![([0, 0, 0], 1), ([1, 0, 0], 0)]),
            ],
        },
        Known {
            name: "a slanted side, and no area",
            at: vec![],
            frames: vec![frame(vec![slanted, thin], vec![([0, 0, 0], 3), ([1, 0, 0], 3), ([0, 1, 0], 3)])],
        },
    ]
}
