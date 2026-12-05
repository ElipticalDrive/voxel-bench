//! An orthographic camera as the camera data gives it: parallel rays along the direction from
//! the eye to the target (y up), from points of the plane through the eye across that
//! direction; the view `extent` cells high (a knob), as wide as the frame's aspect says, moved
//! up by the camera data's lens shift in half-heights. The camera data's field of view is not
//! read. Its WGSL bounds are the whole frame (always right).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Vec3, Write, math};

/// The camera: eye, its three axes, half the view's height and the shift.
pub struct Orthographic {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    half: f32,
    shift: f32,
}

impl Camera for Orthographic {
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Ray {
        let aspect = screen[0] as f32 / screen[1] as f32;
        let u = ((px[0] as f32 + 0.5) / screen[0] as f32 * 2.0 - 1.0) * self.half * aspect;
        let v = (1.0 - (px[1] as f32 + 0.5) / screen[1] as f32 * 2.0 + self.shift) * self.half;
        Ray { origin: math::add(self.eye, math::add(math::scale(self.right, u), math::scale(self.up, v))), dir: self.forward }
    }
}

impl Orthographic {
    /// Looking from `eye` at `target` (y up), the view `extent` high, moved up by `shift`.
    /// The axes are found in `f64` and rounded once (once a frame; the rays stay `f32`).
    fn looking(eye: Vec3, target: Vec3, extent: f32, shift: f32) -> Orthographic {
        type V = [f64; 3];
        let unit = |a: V| a.map(|x| x / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt());
        let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let forward = unit([0, 1, 2].map(|i| f64::from(target[i]) - f64::from(eye[i])));
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let f32s = |v: V| v.map(|x| x as f32);
        Orthographic { eye, forward: f32s(forward), right: f32s(right), up: f32s(cross(right, forward)), half: extent / 2.0, shift }
    }
    /// What its WGSL binding holds: eye, forward, right, up, half the height, the shift.
    fn words(&self) -> Vec<u32> {
        let floats = [self.eye, self.forward, self.right, self.up].concat();
        floats.iter().chain([&self.half, &self.shift]).map(|f| f.to_bits()).collect()
    }
    fn of_words(w: &[u32]) -> Orthographic {
        let f = |i: usize| f32::from_bits(w[i]);
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        Orthographic { eye: v(0), forward: v(3), right: v(6), up: v(9), half: f(12), shift: f(13) }
    }
}

pub struct Node {
    extent: f32,
    camera: Arc<Orthographic>,
    version: u64,
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Orthographic> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let p = io.input::<View>(0);
            let aimed = Orthographic::looking(p.eye, p.target, self.extent, p.shift);
            if aimed.words() != self.camera.words() {
                self.camera = Arc::new(aimed);
                self.version += 1;
            }
        } else {
            camera::give(io, 0, camera(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.camera.words()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let words = words.into_iter().next().expect("the camera's binding");
        self.camera = Arc::new(Orthographic::of_words(&words));
        self.version += 1;
    }
}

const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.p: array<f32, 14>;
fn $self.camera.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let half = $self.p[12];
    let u = (f32(px.x) * 2.0 + 1.0 - f32(screen.x)) / f32(screen.y) * half;
    let v = ((f32(screen.y) - 1.0 - f32(px.y) * 2.0) / f32(screen.y) + $self.p[13]) * half;
    return Ray(eye + (right * u + up * v), forward);
}
fn $self.camera.bounds(lo: vec3<f32>, hi: vec3<f32>, screen: vec2<u32>) -> vec4<u32> {
    return vec4<u32>(0u, 0u, screen);
}
fn $self.unit(v: vec3<f32>) -> vec3<f32> {
    return v * (1.0 / sqrt(v.x * v.x + v.y * v.y + v.z * v.z));
}
fn $self.aim() {
    let pose = $any.view(0u);
    let eye = vec3<f32>(pose.x, pose.y, pose.z);
    let forward = $self.unit(vec3<f32>(pose.tx, pose.ty, pose.tz) - eye);
    let right = $self.unit(vec3<f32>(forward.y * 0.0 - forward.z * 1.0, forward.z * 0.0 - forward.x * 0.0, forward.x * 1.0 - forward.y * 0.0));
    let up = vec3<f32>(right.y * forward.z - right.z * forward.y, right.z * forward.x - right.x * forward.z, right.x * forward.y - right.y * forward.x);
    $self.p[0] = eye.x; $self.p[1] = eye.y; $self.p[2] = eye.z;
    $self.p[3] = forward.x; $self.p[4] = forward.y; $self.p[5] = forward.z;
    $self.p[6] = right.x; $self.p[7] = right.y; $self.p[8] = right.z;
    $self.p[9] = up.x; $self.p[10] = up.y; $self.p[11] = up.z;
    $self.p[12] = f32($knob.extent) / 2.0; $self.p[13] = pose.shift;
}
";

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: vec![KnobDecl { name: "extent", default: 32.0, doc: "the view's height in cells", ..Default::default() }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("aim", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("camera", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "technique"), ("projection", "orthographic")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "An orthographic camera as the camera data gives it (pose, lens shift), the view's height a knob; y is up.",
            mr_core::node_maker(|k| {
                let extent = k.get("extent") as f32;
                let p = View::EMPTY;
                Box::new(Node { extent, camera: Arc::new(Orthographic::looking(p.eye, p.target, extent, p.shift)), version: 0 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_are_parallel_and_their_origins_span_the_extent() {
        let view = View { eye: [1.0, 2.0, 3.0], target: [5.0, 2.0, 3.0], ..View::EMPTY };
        let cam = Orthographic::looking(view.eye, view.target, 10.0, 0.0);
        let screen = [21, 11];
        for y in 0..screen[1] {
            for x in 0..screen[0] {
                assert_eq!(cam.ray([x, y], screen).dir, [1.0, 0.0, 0.0]);
            }
        }
        // Pixel centres: the middle one at the eye, the top row's 5 cells less half a pixel
        // above it, the last column's half the width less half a pixel to the side.
        let mid = cam.ray([10, 5], screen).origin;
        assert!(math::sub(mid, view.eye).iter().all(|d| d.abs() < 1e-6), "{mid:?}");
        let top = cam.ray([10, 0], screen).origin;
        assert!((top[1] - (2.0 + 5.0 - 10.0 / 22.0)).abs() < 1e-5, "{top:?}");
        let side = cam.ray([20, 5], screen).origin;
        let dist = math::sub(side, view.eye).iter().map(|d| d * d).sum::<f32>().sqrt();
        assert!((dist - (10.0 * 21.0 / 11.0 / 2.0 - 10.0 / 22.0)).abs() < 1e-4, "{side:?}");
        assert_eq!(Orthographic::of_words(&cam.words()).words(), cam.words());
    }
}
