//! Known answers, derived by hand.
use std::sync::Arc;

use crate::edges::instances::{self, Instance};
use crate::edges::triangles::{self, Coordinates, Cornered, Full, Triangle};
use mr_core::known::{Expect, Frame, Known, given};

type Corners = [[f32; 3]; 3];

/// The corners (0,0,0), (1,0,0), (0,1,0).
const T: Corners = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

/// A triangle as the checks hand it over, holding its coordinates.
fn tri(corners: Corners, material: u16, at: [[f32; 2]; 3]) -> Triangle<Full> {
    Triangle { corners, material, parts: triangles::none() }.with::<Coordinates>(|| Cornered { picture: 1, at })
}

/// [`T`] with material 3, and another with material 5, each with coordinates of its own.
fn first(corners: Corners) -> Triangle<Full> {
    tri(corners, 3, [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])
}

fn second(corners: Corners) -> Triangle<Full> {
    tri(corners, 5, [[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]])
}

/// The identity with its first row and shift replaced.
fn instance(row: [f32; 3], shift: [f32; 3]) -> Instance {
    let mut i = Instance::IDENTITY;
    i.m[0][..3].copy_from_slice(&row);
    for (r, s) in i.m.iter_mut().zip(shift) {
        r[3] = s;
    }
    i
}

fn frame(list: Vec<Instance>, mesh: Vec<Triangle<Full>>, want: Vec<Triangle<Full>>) -> Frame {
    let list: instances::Value = Arc::new(list);
    Frame { inputs: vec![given(list), given(triangles::Value::of(&mesh))], expect: vec![Some(Expect::stored(triangles::Value::of(&want)))] }
}

pub fn answers() -> Vec<Known> {
    let same = Instance::IDENTITY;
    let shifted = instance([1.0, 0.0, 0.0], [5.0, 0.0, 0.0]);
    let mirrored = instance([-1.0, 0.0, 0.0], [0.0; 3]);
    let up = instance([1.0, 0.0, 0.0], [0.0, 0.0, 2.0]);
    let moved: Corners = [[5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [5.0, 1.0, 0.0]];
    let raised: Corners = [[0.0, 0.0, 2.0], [1.0, 0.0, 2.0], [0.0, 1.0, 2.0]];
    let third: f32 = 1.0 / 3.0;
    // x + y - 2^24 at x = 2^24, y = 1: 1 in f64; in f32, 2^24 + 1 rounds to 2^24 first.
    let large = 16_777_216.0;
    let cancelling = instance([1.0, 1.0, 0.0], [-large, 0.0, 0.0]);
    let far: Corners = [[large, 1.0, 0.0], [large, 0.0, 0.0], [large, 2.0, 0.0]];
    let near: Corners = [[1.0, 1.0, 0.0], [0.0, 0.0, 0.0], [2.0, 2.0, 0.0]];
    vec![
        Known {
            name: "where it is and shifted, then mirrored",
            at: vec![],
            frames: vec![
                frame(vec![same, shifted], vec![first(T)], vec![first(T), first(moved)]),
                frame(vec![mirrored], vec![first(T)], vec![first([[0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])]),
            ],
        },
        Known {
            name: "listed copy by copy; no instances, no triangles",
            at: vec![],
            frames: vec![
                frame(vec![same, up], vec![first(T), second(moved)], vec![
                    first(T),
                    second(moved),
                    first(raised),
                    second([[5.0, 0.0, 2.0], [6.0, 0.0, 2.0], [5.0, 1.0, 2.0]]),
                ]),
                frame(vec![], vec![first(T)], vec![]),
            ],
        },
        Known {
            name: "rounded to f32 once, last",
            at: vec![],
            frames: vec![
                frame(vec![instance([third, 0.0, 0.0], [0.0; 3])], vec![first(T)], vec![first([[0.0, 0.0, 0.0], [third, 0.0, 0.0], [0.0, 1.0, 0.0]])]),
                frame(vec![cancelling], vec![first(far)], vec![first(near)]),
            ],
        },
    ]
}
