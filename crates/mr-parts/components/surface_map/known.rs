//! Known answers, derived by hand: the column at (x, z) runs from the lowest to the highest
//! non-empty cell there, of the highest one's material (none where no cell is); the filled
//! volume is every column's cells, gaps included, of its column's material.
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column},
    voxel_volume,
    world_changes::{self, Change},
};
use mr_core::known::{Frame, Known, given};

fn frame(changes: Vec<([i32; 3], u16)>, columns: Vec<([i32; 2], Option<Column>)>, filled: Vec<([i32; 3], u16)>) -> Frame {
    let changes: world_changes::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(heightfield::answers(columns)), Some(voxel_volume::answers(filled))] }
}

fn column(bottom: i32, top: i32, material: u16) -> Option<Column> {
    Some(Column { bottom, top, material })
}

pub fn answers() -> Vec<Known> {
    let screen = mr_core::Screen { w: 1, h: 1 };
    vec![
        Known {
            name: "a gap filled, the top's material; the top removed",
            screen,
            frames: vec![
                // At (0, 0) cells y = 0 (1) and y = 2 (3), y = 1 empty; at (1, 0) y = 0 (2).
                frame(
                    vec![([0, 0, 0], 1), ([0, 2, 0], 3), ([1, 0, 0], 2)],
                    // (0, 0): y 0..=2 of the top's 3; (1, 0): y 0..=0 of 2; (2, 0), (0, 1): none.
                    vec![([0, 0], column(0, 2, 3)), ([1, 0], column(0, 0, 2)), ([2, 0], None), ([0, 1], None)],
                    // Filled: (0, 0)'s y 0, 1 (the gap), 2 all 3, y 3 empty; (1, 0)'s y 0 is 2, y 1 empty.
                    vec![([0, 0, 0], 3), ([0, 1, 0], 3), ([0, 2, 0], 3), ([0, 3, 0], 0), ([1, 0, 0], 2), ([1, 1, 0], 0)],
                ),
                // [0,2,0] removed: (0, 0) is y 0..=0 of 1; the former gap empty.
                frame(vec![([0, 2, 0], 0)], vec![([0, 0], column(0, 0, 1))], vec![([0, 0, 0], 1), ([0, 1, 0], 0), ([0, 2, 0], 0)]),
            ],
        },
        Known {
            name: "one cell off the origin",
            screen,
            // Only [3,5,-2] (4): the column (3, -2) is y 5..=5 of 4; nothing at (0, 0).
            frames: vec![frame(vec![([3, 5, -2], 4)], vec![([3, -2], column(5, 5, 4)), ([0, 0], None)], vec![([3, 5, -2], 4), ([3, 4, -2], 0)])],
        },
    ]
}
