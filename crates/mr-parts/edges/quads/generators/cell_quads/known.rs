//! Known answers, derived by hand (the faces the quads must cover, as face_list's): every side of a non-empty cell whose neighbour across that
//! side is empty, with the cell's material; cells keep their material from frame to frame.
use std::sync::Arc;

use crate::edges::{
    faces::Face,
    quads,
    the_world::geometry::{self, Change},
};
use mr_core::known::{Frame, Known, given};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// The sides of `cell` with the normals `sides`.
fn sides(cell: [i32; 3], material: u16, sides: &[[i8; 3]]) -> Vec<Face> {
    sides.iter().map(|&normal| Face { cell, normal, material }).collect()
}

fn frame(changes: Vec<([i32; 3], u16)>, faces: Vec<Face>) -> Frame {
    let changes: geometry::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(quads::answers(faces.into_iter().map(|f| (f.cell, f.normal, f.material)).collect()))] }
}

pub fn answers() -> Vec<Known> {
    let all_but = |n: [i8; 3]| SIDES.iter().copied().filter(|&s| s != n).collect::<Vec<_>>();
    vec![
        Known {
            name: "a cell, a neighbour hiding one side of each, the first removed",
            at: vec![],
            frames: vec![
                // A [0,0,0] (1) alone: its six sides.
                frame(vec![([0, 0, 0], 1)], sides([0, 0, 0], 1, &SIDES)),
                // B [1,0,0] (2) added: A's +x and B's -x face each other; the other ten remain.
                frame(vec![([1, 0, 0], 2)], [sides([0, 0, 0], 1, &all_but([1, 0, 0])), sides([1, 0, 0], 2, &all_but([-1, 0, 0]))].concat()),
                // A removed: B's six sides.
                frame(vec![([0, 0, 0], 0)], sides([1, 0, 0], 2, &SIDES)),
            ],
        },
        Known {
            name: "cells meeting only along an edge hide nothing",
            at: vec![],
            // [0,0,0] and [1,1,0] (3) share an edge, no side: all twelve sides.
            frames: vec![frame(vec![([0, 0, 0], 3), ([1, 1, 0], 3)], [sides([0, 0, 0], 3, &SIDES), sides([1, 1, 0], 3, &SIDES)].concat())],
        },
    ]
}
