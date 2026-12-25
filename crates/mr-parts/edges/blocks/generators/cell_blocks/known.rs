//! Known answers, derived by hand: the cells the blocks must cover, each once, in any cut: every
//! non-empty cell of the world with its material; cells keep their material from frame to frame,
//! a change to 0 empties one, a change to another material replaces it.
use std::sync::Arc;

use crate::edges::{
    blocks,
    the_world::geometry::{self, Change},
};
use mr_core::known::{Frame, Known, given};

fn frame(changes: Vec<([i32; 3], u16)>, cells: Vec<([i32; 3], u16)>) -> Frame {
    let changes: geometry::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(blocks::answers(cells))] }
}

pub fn answers() -> Vec<Known> {
    vec![
        Known {
            name: "cells added, one removed, one replaced",
            at: vec![],
            frames: vec![
                // Two cells side by side and one apart: all three.
                frame(vec![([0, 0, 0], 1), ([1, 0, 0], 1), ([4, 2, 7], 3)], vec![([0, 0, 0], 1), ([1, 0, 0], 1), ([4, 2, 7], 3)]),
                // [0,0,0] removed, [4,2,7] given material 2: the others remain.
                frame(vec![([0, 0, 0], 0), ([4, 2, 7], 2)], vec![([1, 0, 0], 1), ([4, 2, 7], 2)]),
            ],
        },
        Known {
            name: "negative cells, a world emptied",
            at: vec![],
            frames: vec![
                frame(vec![([-1, -2, -3], 5)], vec![([-1, -2, -3], 5)]),
                frame(vec![([-1, -2, -3], 0)], vec![]),
            ],
        },
    ]
}
