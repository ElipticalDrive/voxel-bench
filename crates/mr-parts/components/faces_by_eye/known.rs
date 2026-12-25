//! Known answers, derived by hand: a face is kept where normal * (eye - plane) >= 0 along its
//! axis. The cell [0, 0, 0] has planes x = 0 (-x side) and x = 1 (+x side), the same for y, z.
//! Eye (5.5, 0.5, 0.5): +x: 4.5 kept; -x: -5.5 dropped; +y: -0.5, -y: -0.5, +z, -z likewise
//! dropped: the +x face alone. Eye (1, 0.5, 5): +x: 0 (in its plane) kept; -x: -1 dropped; +z:
//! 4 kept; -z: -5 dropped; y: -0.5 dropped: +x and +z. Cells [0, 0, 0] (1) and [3, 0, 0] (2)
//! seen from (-1, 2, 0.5): -x of both (planes 0, 3: 1 and 4) kept; +x (planes 1, 4: -2, -5)
//! dropped; +y (plane 1: 1) kept, -y (plane 0: -2) dropped; z: +z -0.5, -z -0.5 dropped.
use std::sync::Arc;

use crate::edges::{
    camera_data::View,
    faces::{self, Face},
};
use mr_core::known::{Frame, Known, given};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

fn sides(cell: [i32; 3], material: u16) -> Vec<Face> {
    SIDES.iter().map(|&normal| Face { cell, normal, material }).collect()
}

fn frame(faces: Vec<Face>, eye: [f32; 3], kept: Vec<Face>) -> Frame {
    let faces: faces::Value = Arc::new(faces);
    Frame { inputs: vec![given(faces), given(View { eye, ..View::EMPTY })], expect: vec![Some(faces::answers(kept))] }
}

pub fn answers() -> Vec<Known> {
    let face = |cell, normal, material| Face { cell, normal, material };
    vec![
        Known {
            name: "one cell seen from outside and from a plane of its faces",
            at: vec![],
            frames: vec![
                frame(sides([0, 0, 0], 1), [5.5, 0.5, 0.5], vec![face([0, 0, 0], [1, 0, 0], 1)]),
                frame(sides([0, 0, 0], 1), [1.0, 0.5, 5.0], vec![face([0, 0, 0], [1, 0, 0], 1), face([0, 0, 0], [0, 0, 1], 1)]),
            ],
        },
        Known {
            name: "two cells on one row seen from the side and above",
            at: vec![],
            frames: vec![frame(
                [sides([0, 0, 0], 1), sides([3, 0, 0], 2)].concat(),
                [-1.0, 2.0, 0.5],
                vec![
                    face([0, 0, 0], [-1, 0, 0], 1),
                    face([3, 0, 0], [-1, 0, 0], 2),
                    face([0, 0, 0], [0, 1, 0], 1),
                    face([3, 0, 0], [0, 1, 0], 2),
                ],
            )],
        },
    ]
}
