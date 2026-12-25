//! Known answers, derived by hand. Looking along +z (y up) the camera's right is -x
//! (forward x up) and its up +y; a pixel's ray is cos(lat) (cos(lon) forward + sin(lon) right)
//! + sin(lat) up.
use crate::edges::camera_data::View;
use crate::edges::camera::exact::rays;
use mr_core::known::{Frame, Known, given};
use mr_core::Ray;

/// A frame of camera data looking from `eye` at `target`, an output of `screen`; field of view,
/// lens shift and height (not read) other than the default, to show it.
fn frame((eye, target): ([f32; 3], [f32; 3]), screen: [u32; 2], asked: Vec<([u32; 2], Ray)>) -> Frame {
    Frame { inputs: vec![given(View { eye, target, w: screen[0], h: screen[1], fov: 90.0, shift: 0.5, height: 8.0, frame: 0 })], expect: vec![Some(rays(asked, screen))] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let s = 0.5f32.sqrt();
    vec![
        // One pixel: longitude and latitude 0, the forward direction from the eye.
        Known {
            name: "one pixel looks at the target",
            at: vec![],
            frames: vec![frame(([1.0, 2.0, 3.0], [1.0, 2.0, 7.0]), [1, 1], vec![([0, 0], ray([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels side by side looking along +z: longitudes -90 and 90 degrees, latitude 0:
        // -right = +x and right = -x.
        Known {
            name: "a quarter turn to each side",
            at: vec![],
            frames: vec![frame(([0.0; 3], [0.0, 0.0, 5.0]), [2, 1], vec![([0, 0], ray([0.0; 3], [1.0, 0.0, 0.0])), ([1, 0], ray([0.0; 3], [-1.0, 0.0, 0.0]))])],
        },
        // Two pixels one above the other: latitudes 45 and -45 degrees, longitude 0:
        // (0, 1, 1) / sqrt 2 and (0, -1, 1) / sqrt 2. Four side by side: longitudes -135, -45, 45,
        // 135 degrees, cos and sin each +-s: -s forward - s right = (s, 0, -s), s forward - s right
        // = (s, 0, s), s forward + s right = (-s, 0, s), -s forward + s right = (-s, 0, -s).
        Known {
            name: "up, down and behind",
            at: vec![],
            frames: vec![
                frame(([0.0; 3], [0.0, 0.0, 5.0]), [1, 2], vec![([0, 0], ray([0.0; 3], [0.0, s, s])), ([0, 1], ray([0.0; 3], [0.0, -s, s]))]),
                frame(([0.0; 3], [0.0, 0.0, 5.0]), [4, 1], vec![([0, 0], ray([0.0; 3], [s, 0.0, -s])), ([1, 0], ray([0.0; 3], [s, 0.0, s])), ([2, 0], ray([0.0; 3], [-s, 0.0, s])), ([3, 0], ray([0.0; 3], [-s, 0.0, -s]))]),
            ],
        },
    ]
}
