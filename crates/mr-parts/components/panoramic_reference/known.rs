//! Known answers, derived by hand. Looking along +z (y up) the camera's right is -x
//! (forward x up) and its up +y; a pixel's ray is cos(lat) (cos(lon) forward + sin(lon) right)
//! + sin(lat) up.
use crate::edges::{camera, camera_data::View};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Rays asked of the camera at pixels, each within a millionth of what it must be.
fn rays(asked: Vec<([u32; 2], Ray)>, screen: [u32; 2]) -> Expect {
    Expect::asked::<camera::Value>(move |cam| {
        let mut wrong = vec![];
        for (px, want) in &asked {
            let got = cam.ray(*px, screen);
            let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-6);
            if !near(got.origin, want.origin) || !near(got.dir, want.dir) {
                wrong.push(format!("pixel {px:?}: {got:?}, not {want:?}"));
            }
        }
        wrong
    })
}

/// A frame of camera data looking from `eye` at `target`, an output of `screen`; field of view
/// and lens shift (not read) other than the default, to show it.
fn frame((eye, target): ([f32; 3], [f32; 3]), screen: [u32; 2], asked: Vec<([u32; 2], Ray)>) -> Frame {
    Frame { inputs: vec![given(View { eye, target, w: screen[0], h: screen[1], fov: 90.0, shift: 0.5 })], expect: vec![Some(rays(asked, screen))] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let s = 0.5f32.sqrt();
    vec![
        // One pixel: longitude and latitude 0, the forward direction from the eye.
        Known {
            name: "one pixel looks at the target",
            frames: vec![frame(([1.0, 2.0, 3.0], [1.0, 2.0, 7.0]), [1, 1], vec![([0, 0], ray([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels side by side looking along +z: longitudes -90 and 90 degrees, latitude 0:
        // -right = +x and right = -x.
        Known {
            name: "a quarter turn to each side",
            frames: vec![frame(([0.0; 3], [0.0, 0.0, 5.0]), [2, 1], vec![([0, 0], ray([0.0; 3], [1.0, 0.0, 0.0])), ([1, 0], ray([0.0; 3], [-1.0, 0.0, 0.0]))])],
        },
        // Two pixels one above the other: latitudes 45 and -45 degrees, longitude 0:
        // (0, 1, 1) / sqrt 2 and (0, -1, 1) / sqrt 2. Four side by side: longitudes -135, -45, 45,
        // 135 degrees, cos and sin each +-s: -s forward - s right = (s, 0, -s), s forward - s right
        // = (s, 0, s), s forward + s right = (-s, 0, s), -s forward + s right = (-s, 0, -s).
        Known {
            name: "up, down and behind",
            frames: vec![
                frame(([0.0; 3], [0.0, 0.0, 5.0]), [1, 2], vec![([0, 0], ray([0.0; 3], [0.0, s, s])), ([0, 1], ray([0.0; 3], [0.0, -s, s]))]),
                frame(([0.0; 3], [0.0, 0.0, 5.0]), [4, 1], vec![([0, 0], ray([0.0; 3], [s, 0.0, -s])), ([1, 0], ray([0.0; 3], [s, 0.0, s])), ([2, 0], ray([0.0; 3], [-s, 0.0, s])), ([3, 0], ray([0.0; 3], [-s, 0.0, -s]))]),
            ],
        },
    ]
}
