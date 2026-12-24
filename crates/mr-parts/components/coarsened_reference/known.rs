//! Known answers, derived by hand. The camera is a pinhole with a field of view of 90 degrees
//! on a frame 2 pixels high, so that the footprint at a distance is the distance (to the
//! rounding of the tangent, which no case is near): a cell is at level 0 below 2, at level 1
//! below 4 and at level 2 below 8.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Pinhole},
    camera_data::View,
    voxel_volume::{self, Given},
};
use mr_core::known::{Frame, Known, given};

/// A case's frame: `cells` within `bounds` seen from `eye` along +z, and what is asked.
fn frame(eye: [f32; 3], bounds: ([i32; 3], [i32; 3]), cells: Vec<([i32; 3], u16)>, asked: Vec<([i32; 3], u16)>) -> Frame {
    let volume: voxel_volume::Value = Arc::new(Given { bounds, cells });
    let cam: camera::Value = Arc::new(Pinhole::looking(eye, [eye[0], eye[1], eye[2] + 1.0], 90.0, 0.0));
    let view = View { w: 2, h: 2, ..View::EMPTY };
    Frame {
        inputs: vec![given(volume), given(cam), given(view)],
        expect: vec![Some(voxel_volume::answers(asked))],
    }
}

/// The cells of the cube of `side` cells a side at the origin.
fn cube(side: i32) -> impl Iterator<Item = [i32; 3]> {
    (0..side).flat_map(move |z| (0..side).flat_map(move |y| (0..side).map(move |x| [x, y, z])))
}

/// Cells of the cube of 4 a side, filled where x + y + z is odd, each its own material.
fn checkers() -> Vec<([i32; 3], u16)> {
    let odd = cube(4).filter(|c| (c[0] + c[1] + c[2]) % 2 == 1);
    odd.map(|c| (c, (1 + c[0] + 2 * c[1] + 4 * c[2]) as u16)).collect()
}

pub fn answers() -> Vec<Known> {
    let one = ([0; 3], [1; 3]);
    let near = [0.5, 0.5, -0.5];
    // From here the cells of the cube of 4 lie 4.5 to 7.8 away, those of x in -1 and 4 at 5.4.
    let far = [2.0, 2.0, -4.0];
    let filled = cube(4).map(|c| (c, 5)).chain([([4, 0, 0], 0), ([-1, 0, 0], 0)]).collect();
    vec![
        Known {
            name: "one cell seen from near answers itself, then another",
            frames: vec![
                frame(near, one, vec![([0, 0, 0], 5)], vec![([0, 0, 0], 5), ([1, 0, 0], 0)]),
                frame(near, ([1, 0, 0], [2, 1, 1]), vec![([1, 0, 0], 6)], vec![([0, 0, 0], 0), ([1, 0, 0], 6)]),
            ],
        },
        Known {
            name: "one cell seen from far fills its cube of 4",
            frames: vec![frame(far, one, vec![([0, 0, 0], 5)], filled)],
        },
        Known {
            name: "a checkerboard across the levels' boundaries, the first filled cell in (z, y, x) order",
            frames: vec![frame(
                [0.5, 0.5, -1.0],
                ([0; 3], [4; 3]),
                checkers(),
                // At level 0 (1.5 to 1.8 away), at level 1 (2.5 to 3.5) and at level 2 (4.5).
                vec![
                    ([0, 0, 0], 0),
                    ([1, 0, 0], 2),
                    ([0, 1, 0], 3),
                    ([0, 0, 1], 2),
                    ([1, 0, 1], 2),
                    ([0, 0, 2], 10),
                    ([0, 0, 3], 2),
                ],
            )],
        },
    ]
}

/// At `levels` 0 the reference gives its input back, however far it is seen.
#[cfg(test)]
pub fn input_at_no_levels(mut c: mr_core::Component) {
    c.knobs.iter_mut().find(|k| k.name == "levels").expect("the knob").default = 0.0;
    let asked = cube(5).map(|c| (c, checkers().iter().find(|(at, _)| *at == c).map_or(0, |x| x.1))).collect();
    let far = frame([2.0, 2.0, -40.0], ([0; 3], [4; 3]), checkers(), asked);
    let known = Known { name: "no levels", frames: vec![far] };
    mr_core::known::run(&c, &known).unwrap();
}
