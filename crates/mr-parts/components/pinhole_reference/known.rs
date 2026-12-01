//! Known answers, derived by hand with the default field of view, 60 degrees: half the image
//! plane's height at distance 1 is tan 30° = 1/√3. Looking along +z (y up) the camera's right is
//! -x (forward × up) and its up +y.
use crate::edges::{camera, pose::Pose};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Ray, Screen};

/// Rays asked of the camera at pixels, each within a millionth of what it must be.
fn rays(asked: Vec<([u32; 2], Ray)>, screen: Screen) -> Expect {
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

fn frame(pose: Pose, screen: Screen, asked: Vec<([u32; 2], Ray)>) -> Frame {
    Frame { inputs: vec![given(pose)], expect: vec![Some(rays(asked, screen))] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let one = Screen { w: 1, h: 1 };
    let wide = Screen { w: 2, h: 1 };
    let s = 0.5f32.sqrt();
    vec![
        // One pixel: its centre is the middle of the image, so its ray is the forward direction
        // from the eye.
        Known {
            name: "one pixel looks at the target",
            screen: one,
            frames: vec![frame(Pose { eye: [1.0, 2.0, 3.0], target: [1.0, 2.0, 7.0] }, one, vec![([0, 0], ray([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))])],
        },
        // Two pixels side by side (aspect 2), looking along +z: centres at u = ∓1/2 · 2 · (1/√3)
        // = ∓1/√3 along right (-x), so the directions are (±1/√3, 0, 1), of length 2/√3:
        // (±1/2, 0, √3/2), the left pixel's to +x.
        Known {
            name: "pixels across the image",
            screen: wide,
            frames: vec![frame(
                Pose { eye: [0.0; 3], target: [0.0, 0.0, 5.0] },
                wide,
                vec![([0, 0], ray([0.0; 3], [0.5, 0.0, 0.75f32.sqrt()])), ([1, 0], ray([0.0; 3], [-0.5, 0.0, 0.75f32.sqrt()]))],
            )],
        },
        // The camera follows the pose of each frame: looking along -x, then down at 45° to +z.
        Known {
            name: "a new pose each frame",
            screen: one,
            frames: vec![
                frame(Pose { eye: [0.0; 3], target: [-5.0, 0.0, 0.0] }, one, vec![([0, 0], ray([0.0; 3], [-1.0, 0.0, 0.0]))]),
                frame(Pose { eye: [0.0, 3.0, 0.0], target: [0.0, 0.0, 3.0] }, one, vec![([0, 0], ray([0.0, 3.0, 0.0], [0.0, -s, s]))]),
            ],
        },
    ]
}
