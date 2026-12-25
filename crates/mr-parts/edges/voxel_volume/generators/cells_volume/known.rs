//! Known answers, derived by hand: a cell holds the material of its last change (0 empties
//! it); a cell never changed is empty; the bounds hold every non-empty cell.
use std::sync::Arc;

use crate::edges::{
    voxel_volume,
    the_world::geometry::{self, Change},
};
use mr_core::known::{Frame, Known, given};

fn frame(changes: Vec<([i32; 3], u16)>, asked: Vec<([i32; 3], u16)>) -> Frame {
    let changes: geometry::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(voxel_volume::answers(asked))] }
}

pub fn answers() -> Vec<Known> {
    vec![
        Known {
            name: "cells set, then one emptied and one changed",
            at: vec![],
            frames: vec![
                // Set [0,0,0] to 1 and [2,1,0] to 4; [1,0,0] and [5,5,5] never set.
                frame(vec![([0, 0, 0], 1), ([2, 1, 0], 4)], vec![([0, 0, 0], 1), ([2, 1, 0], 4), ([1, 0, 0], 0), ([5, 5, 5], 0)]),
                // [2,1,0] emptied, [0,0,0] now 2.
                frame(vec![([2, 1, 0], 0), ([0, 0, 0], 2)], vec![([0, 0, 0], 2), ([2, 1, 0], 0)]),
            ],
        },
        Known {
            name: "negative coordinates",
            at: vec![],
            // Only [-3,0,-1] set, to 5; its neighbours and the origin empty.
            frames: vec![frame(vec![([-3, 0, -1], 5)], vec![([-3, 0, -1], 5), ([0, 0, 0], 0), ([-3, 1, -1], 0)])],
        },
    ]
}
