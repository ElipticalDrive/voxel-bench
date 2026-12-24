//! What the references of cameras share, written once for them to draw on: vectors in `f64`
//! ([`sub`], [`dot`], [`cross`], [`unit`]), a camera's axes aimed from the eye at the target with y up
//! ([`aimed`]), and the known answer of rays asked at pixels ([`rays`]).
use super::Camera;
use mr_core::Ray;
use mr_core::known::Expect;

/// A vector in `f64`.
pub type V = [f64; 3];

pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn unit(a: V) -> V {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|x| x / l)
}

/// A camera's eye and the three axes of its view.
pub(crate) struct Axes {
    pub eye: V,
    pub forward: V,
    pub right: V,
    pub up: V,
}

/// The axes of a camera looking from `eye` at `target`, y up: right is forward × up.
pub(crate) fn aimed(eye: [f32; 3], target: [f32; 3]) -> Axes {
    let eye = eye.map(f64::from);
    let forward = unit(sub(target.map(f64::from), eye));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    Axes { eye, forward, right, up: cross(right, forward) }
}

/// Rays asked of the camera at pixels of a frame `screen`, each within a millionth of what it
/// must be.
pub fn rays(asked: Vec<([u32; 2], Ray)>, screen: [u32; 2]) -> Expect {
    Expect::asked::<super::Value>(move |cam| {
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
