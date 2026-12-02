//! Known answers, derived by hand, most with the default field of view, 60 degrees: half the
//! image plane's height at distance 1 is tan 30° = 1/√3. Looking along +z (y up) the camera's right is
//! -x (forward × up) and its up +y.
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

/// A frame of camera data looking from `eye` at `target`, an output of `screen`, the default
/// field of view and no lens shift.
fn frame(pose: ([f32; 3], [f32; 3]), screen: [u32; 2], asked: Vec<([u32; 2], Ray)>) -> Frame {
    lens(pose, screen, (View::EMPTY.fov, View::EMPTY.shift), asked)
}

/// [`frame`] with the field of view `fov` (degrees) and the lens shift `shift`.
fn lens((eye, target): ([f32; 3], [f32; 3]), screen: [u32; 2], (fov, shift): (f32, f32), asked: Vec<([u32; 2], Ray)>) -> Frame {
    Frame { inputs: vec![given(View { eye, target, w: screen[0], h: screen[1], fov, shift })], expect: vec![Some(rays(asked, screen))] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let one = [1, 1];
    let wide = [2, 1];
    let s = 0.5f32.sqrt();
    vec![
        // One pixel: its centre is the middle of the image, so its ray is the forward direction
        // from the eye.
        Known {
            name: "one pixel looks at the target",
            frames: vec![frame(([1.0, 2.0, 3.0], [1.0, 2.0, 7.0]), one, vec![([0, 0], ray([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels side by side (aspect 2), looking along +z: centres at u = ∓1/2 · 2 · (1/√3)
        // = ∓1/√3 along right (-x), so the directions are (±1/√3, 0, 1), of length 2/√3:
        // (±1/2, 0, √3/2), the left pixel's to +x.
        Known {
            name: "pixels across the image",
            frames: vec![frame(
                ([0.0; 3], [0.0, 0.0, 5.0]),
                wide,
                vec![([0, 0], ray([0.0; 3], [0.5, 0.0, 0.75f32.sqrt()])), ([1, 0], ray([0.0; 3], [-0.5, 0.0, 0.75f32.sqrt()]))],
            )],
        },
        // The camera follows the pose of each frame: looking along -x, then down at 45° to +z.
        Known {
            name: "a new pose each frame",
            frames: vec![
                frame(([0.0; 3], [-5.0, 0.0, 0.0]), one, vec![([0, 0], ray([0.0; 3], [-1.0, 0.0, 0.0]))]),
                frame(([0.0, 3.0, 0.0], [0.0, 0.0, 3.0]), one, vec![([0, 0], ray([0.0, 3.0, 0.0], [0.0, -s, s]))]),
            ],
        },
        // A field of view of 90 degrees: half the image plane's height is tan 45° = 1. Two
        // pixels side by side looking along +z: centres at u = ∓1/2 · 2 · 1 = ∓1 along right
        // (-x), directions (±1, 0, 1) / √2.
        Known {
            name: "the field of view the camera data gives",
            frames: vec![lens(([0.0; 3], [0.0, 0.0, 5.0]), wide, (90.0, 0.0), vec![([0, 0], ray([0.0; 3], [s, 0.0, s])), ([1, 0], ray([0.0; 3], [-s, 0.0, s]))])],
        },
        // A lens shift of 1 at 90 degrees: the one pixel's centre moved up by one half-height
        // (1) from the middle, its direction (0, 1, 1) / √2; the eye stays level. A shift of -1/2
        // at 60 degrees: down by 1/(2√3), the direction (0, -1/(2√3), 1) of length √13 / (2√3):
        // (0, -1, 2√3) / √13.
        Known {
            name: "the lens shift the camera data gives",
            frames: vec![
                lens(([0.0; 3], [0.0, 0.0, 5.0]), one, (90.0, 1.0), vec![([0, 0], ray([0.0; 3], [0.0, s, s]))]),
                lens(([0.0; 3], [0.0, 0.0, 5.0]), one, (60.0, -0.5), vec![([0, 0], ray([0.0; 3], [0.0, -1.0 / 13f32.sqrt(), 12f32.sqrt() / 13f32.sqrt()]))]),
            ],
        },
    ]
}
