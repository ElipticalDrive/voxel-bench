//! An orthographic camera as the camera data gives it: parallel rays along the direction from
//! the eye to the target (y up), from points of the plane through the eye across that
//! direction; the view as many cells high as the camera data's height says, as wide as the
//! frame's aspect says, moved up by the camera data's lens shift in half-heights. The camera
//! data's field of view is not read. Its WGSL bounds are the whole frame (always right).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Cast, Cone},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Vec3, Write, math};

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
    /// Its footprint: a pixel's height wide (the view's height over the frame's in pixels),
    /// spreading not at all. One formula with [`WGSL`]'s, from the frame's middle, exact, and
    /// divided last, as the pinhole's: another rounds a column in the plane between two layers of
    /// cells to one side of it.
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        let (w, h) = (screen[0] as f32, screen[1] as f32);
        let u = (px[0] as f32 * 2.0 + 1.0 - w) / h * self.half;
        let v = ((h - 1.0 - px[1] as f32 * 2.0) / h + self.shift) * self.half;
        let ray = Ray { origin: math::add(self.eye, math::add(math::scale(self.right, u), math::scale(self.up, v))), dir: self.forward };
        Cast { ray, cone: Cone { width: 2.0 * self.half / screen[1].max(1) as f32, spread: 0.0 } }
    }
    /// The inverse of `ray`; nothing behind the plane through the eye.
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        let (w, h) = (screen[0] as f32, screen[1] as f32);
        let aspect = w / h;
        let d = math::sub(p, self.eye);
        if math::dot(d, self.forward) < 0.0 {
            return None;
        }
        let x = (math::dot(d, self.right) / (self.half * aspect) + 1.0) / 2.0 * w - 0.5;
        let y = (1.0 + self.shift - math::dot(d, self.up) / self.half) / 2.0 * h - 0.5;
        Some([x, y])
    }
}

impl Orthographic {
    /// Looking from `eye` at `target` (y up), the view `height` cells high, moved up by `shift`.
    fn looking(eye: Vec3, target: Vec3, height: f32, shift: f32) -> Orthographic {
        let [forward, right, up] = camera::axes(eye, target);
        Orthographic { eye, forward, right, up, half: height / 2.0, shift }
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
            let aimed = Orthographic::looking(p.eye, p.target, p.height, p.shift);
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

const WGSL: &str = concat!(
    "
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
fn $self.camera.cone(screen: vec2<u32>) -> vec2<f32> {
    return vec2<f32>($self.divide(2.0 * $self.p[12], f32(max(screen.y, 1u))), 0.0);
}
",
    crate::divide::divide_wgsl!(),
    camera::whole_frame_wgsl!(),
    camera::aim_wgsl!("    $self.p[12] = pose.height / 2.0; $self.p[13] = pose.shift;\n"),
);

pub type Is<'s> = crate::nodes::view_camera::ViewCamera<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("aim", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("camera", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "technique"), ("projection", "orthographic")],
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 4)]),
        ..Component::new(
            "An orthographic camera as the camera data gives it (pose, lens shift, the view's height); y is up.",
            mr_core::node_maker(|_| {
                let p = View::EMPTY;
                Box::new(Node { camera: Arc::new(Orthographic::looking(p.eye, p.target, p.height, p.shift)), version: 0 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An orthographic camera's footprint stays as wide at every distance, as its rays stay apart.
    #[test]
    fn its_footprint_is_its_rays_width() {
        camera::footprint_holds(&Orthographic::looking([-30.0, 12.0, -40.0], [2.5, 0.5, 0.5], 20.0, 0.0), 1.0);
    }

    #[test]
    fn a_point_of_a_pixel_s_ray_is_seen_at_that_pixel() {
        let cam = Orthographic::looking([-30.0, 12.0, -40.0], [2.5, 0.5, 0.5], 20.0, 0.25);
        camera::pixel_holds(&cam);
        assert_eq!(cam.pixel([-62.5, 23.5, -80.5], [33, 33]), None);
    }

    /// A column of pixels whose rays start exactly in the plane between two layers of cells starts
    /// there, not a rounding step beside it, where its rays would meet the cells of one side alone.
    #[test]
    fn a_column_exactly_between_cells_stays_there() {
        for ([w, h], height) in [([9, 24], 12.0), ([9, 24], 24.0), ([33, 33], 33.0), ([7, 3], 3.0)] {
            let cam = Orthographic::looking([-6.0, 2.5, -9.0], [-6.0, 2.5, 4.0], height, 0.0);
            for x in 0..w {
                let across = (f64::from(x) * 2.0 + 1.0 - f64::from(w)) / f64::from(h) * f64::from(height) / 2.0;
                if across.fract() == 0.0 {
                    assert_eq!(f64::from(cam.ray([x, 0], [w, h]).ray.origin[0]), -6.0 - across, "column {x} of {w}x{h}, {height} high");
                }
            }
        }
    }

    #[test]
    fn rays_are_parallel_and_their_origins_span_the_height() {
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
