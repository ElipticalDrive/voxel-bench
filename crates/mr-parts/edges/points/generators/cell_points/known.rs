//! Known answers, derived by hand: the cells the points must stand in, each once, in any order:
//! every non-empty cell with at least one of its six neighbours empty, with its material; cells
//! keep their material from frame to frame.
use std::sync::Arc;

use crate::edges::{
    points,
    the_world::geometry::{self, Change},
};
use mr_core::known::{Frame, Known, given};

fn frame(changes: Vec<([i32; 3], u16)>, cells: Vec<([i32; 3], u16)>) -> Frame {
    let changes: geometry::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(points::answers(cells))] }
}

pub fn answers() -> Vec<Known> {
    // A 3 x 3 x 3 cube of material 1 around [0,0,0] (cells -1..=1): only its middle cell has all
    // six neighbours solid, so the other 26 stand.
    let cube: Vec<([i32; 3], u16)> = (-1..=1).flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| ([x, y, z], 1)))).collect();
    let shell: Vec<([i32; 3], u16)> = cube.iter().copied().filter(|c| c.0 != [0, 0, 0]).collect();
    vec![
        Known {
            name: "a lone cell, a neighbour, a removal",
            at: vec![],
            frames: vec![
                frame(vec![([5, 5, 5], 2)], vec![([5, 5, 5], 2)]),
                // [6,5,5] beside it: each still has five empty sides.
                frame(vec![([6, 5, 5], 3)], vec![([5, 5, 5], 2), ([6, 5, 5], 3)]),
                frame(vec![([5, 5, 5], 0)], vec![([6, 5, 5], 3)]),
            ],
        },
        Known {
            name: "a cell with all six neighbours solid is left out",
            at: vec![],
            frames: vec![
                frame(cube.into_iter().collect(), shell.clone()),
                // The middle one emptied: it is now a hole, and the six cells around it have an
                // empty side: all 26 still stand.
                frame(vec![([0, 0, 0], 0)], shell),
            ],
        },
    ]
}
