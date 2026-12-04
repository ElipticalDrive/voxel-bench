//! Known answers, derived by hand, with the default extent, 32 cells: half the view's height is
//! 16. Looking along +z (y up) the camera's right is -x (forward x up) and its up +y.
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

/// A frame of camera data looking from `eye` at `target`, an output of `screen`, the lens shift
/// `shift`.
fn frame((eye, target): ([f32; 3], [f32; 3]), screen: [u32; 2], shift: f32, asked: Vec<([u32; 2], Ray)>) -> Frame {
    Frame { inputs: vec![given(View { eye, target, w: screen[0], h: screen[1], shift, ..View::EMPTY })], expect: vec![Some(rays(asked, screen))] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    vec![
        // One pixel: its centre is the middle of the view, so its ray starts at the eye, toward
        // the target.
        Known {
            name: "one pixel starts at the eye",
            frames: vec![frame(([1.0, 2.0, 3.0], [1.0, 2.0, 7.0]), [1, 1], 0.0, vec![([0, 0], ray([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels side by side (aspect 2), looking along +z from the origin: centres at
        // u = -+1/2 * 2 * 16 = -+16 along right (-x): the left one from (16, 0, 0), the right
        // one from (-16, 0, 0), both along +z.
        Known {
            name: "pixels across the view, parallel",
            frames: vec![frame(([0.0; 3], [0.0, 0.0, 5.0]), [2, 1], 0.0, vec![([0, 0], ray([16.0, 0.0, 0.0], [0.0, 0.0, 1.0])), ([1, 0], ray([-16.0, 0.0, 0.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels one above the other, looking along -x from (0, 1, 0): right is forward x up
        // = (-1, 0, 0) x (0, 1, 0) = (0, 0, -1); up = right x forward = (0, 1, 0). Centres at
        // v = +-1/2 * 16 = +-8: from (0, 9, 0) and (0, -7, 0). With a shift of 1 both move up by
        // 16: (0, 25, 0) and (0, 9, 0).
        Known {
            name: "rows and the lens shift",
            frames: vec![
                frame(([0.0, 1.0, 0.0], [-3.0, 1.0, 0.0]), [1, 2], 0.0, vec![([0, 0], ray([0.0, 9.0, 0.0], [-1.0, 0.0, 0.0])), ([0, 1], ray([0.0, -7.0, 0.0], [-1.0, 0.0, 0.0]))]),
                frame(([0.0, 1.0, 0.0], [-3.0, 1.0, 0.0]), [1, 2], 1.0, vec![([0, 0], ray([0.0, 25.0, 0.0], [-1.0, 0.0, 0.0])), ([0, 1], ray([0.0, 9.0, 0.0], [-1.0, 0.0, 0.0]))]),
            ],
        },
    ]
}
