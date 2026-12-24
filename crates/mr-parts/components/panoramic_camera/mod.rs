//! A panoramic camera as the camera data gives it: equirectangular rays over the full sphere
//! from the eye, the frame's middle looking at the target (y up); across the frame longitude
//! from -180 to 180 degrees (left to right, behind the eye at both edges), down it latitude from
//! 90 to -90 degrees, each pixel's ray through its centre. The camera data's field of view and
//! lens shift are not read. Its WGSL bounds are the whole frame (always right).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Cast, Cone},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Vec3, Write, math};

/// The camera: eye and its three axes.
pub struct Panoramic {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
}

impl Camera for Panoramic {
    /// Its footprint: no width at the eye, spreading by a pixel's height of latitude (pi over
    /// the frame's height in pixels).
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        let cone = Cone { width: 0.0, spread: std::f32::consts::PI / screen[1].max(1) as f32 };
        Cast { ray: self.through(px, screen), cone }
    }
    /// The inverse of `ray`, across the frame within [-0.5, width - 0.5); nothing at the eye.
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        let (w, h) = (screen[0] as f32, screen[1] as f32);
        let pi = std::f32::consts::PI;
        let d = math::sub(p, self.eye);
        if d == [0.0; 3] {
            return None;
        }
        let (ahead, right) = (math::dot(d, self.forward), math::dot(d, self.right));
        let lon = right.atan2(ahead);
        let lat = math::dot(d, self.up).atan2(ahead.hypot(right));
        let mut x = (lon / pi + 1.0) / 2.0 * w - 0.5;
        // Behind the eye, the right edge is the left one.
        if x >= w - 0.5 {
            x -= w;
        }
        Some([x, (0.5 - lat / pi) * h - 0.5])
    }
}

impl Panoramic {
    /// The ray through the centre of pixel `px` of a frame `screen` wide and high.
    fn through(&self, px: [u32; 2], screen: [u32; 2]) -> Ray {
        let pi = std::f32::consts::PI;
        let lon = ((px[0] as f32 + 0.5) / screen[0] as f32 * 2.0 - 1.0) * pi;
        let lat = (0.5 - (px[1] as f32 + 0.5) / screen[1] as f32) * pi;
        let (c, s) = (lat.cos(), lat.sin());
        let ahead = math::add(math::scale(self.forward, c * lon.cos()), math::scale(self.right, c * lon.sin()));
        Ray { origin: self.eye, dir: math::normalize(math::add(ahead, math::scale(self.up, s))) }
    }
}

/// The camera of the camera data `p`.
fn aimed(p: &View) -> Panoramic {
    let [forward, right, up] = camera::axes(p.eye, p.target);
    Panoramic { eye: p.eye, forward, right, up }
}

impl Panoramic {
    /// What its WGSL binding holds: eye, forward, right, up.
    fn words(&self) -> Vec<u32> {
        [self.eye, self.forward, self.right, self.up].concat().iter().map(|f| f.to_bits()).collect()
    }
    fn of_words(w: &[u32]) -> Panoramic {
        let v = |i: usize| [i, i + 1, i + 2].map(|j| f32::from_bits(w[j]));
        Panoramic { eye: v(0), forward: v(3), right: v(6), up: v(9) }
    }
}

pub struct Node {
    camera: Arc<Panoramic>,
    version: u64,
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Panoramic> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let aimed = aimed(io.input::<View>(0));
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
        self.camera = Arc::new(Panoramic::of_words(&words));
        self.version += 1;
    }
}

const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.p: array<f32, 12>;
fn $self.camera.ray(px: vec2<u32>, screen: vec2<u32>) -> Ray {
    let eye = vec3<f32>($self.p[0], $self.p[1], $self.p[2]);
    let forward = vec3<f32>($self.p[3], $self.p[4], $self.p[5]);
    let right = vec3<f32>($self.p[6], $self.p[7], $self.p[8]);
    let up = vec3<f32>($self.p[9], $self.p[10], $self.p[11]);
    let pi = 3.14159265358979;
    let lon = ((f32(px.x) + 0.5) / f32(screen.x) * 2.0 - 1.0) * pi;
    let lat = (0.5 - (f32(px.y) + 0.5) / f32(screen.y)) * pi;
    let c = cos(lat);
    let dir = forward * (c * cos(lon)) + right * (c * sin(lon)) + up * sin(lat);
    return Ray(eye, dir * (1.0 / sqrt(dot(dir, dir))));
}
fn $self.camera.cone(screen: vec2<u32>) -> vec2<f32> {
    return vec2<f32>(0.0, $self.divide(3.14159265358979, f32(max(screen.y, 1u))));
}
",
    crate::divide::divide_wgsl!(),
    camera::whole_frame_wgsl!(),
    camera::aim_wgsl!(""),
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
        meta: &[("is", "technique"), ("projection", "panoramic")],
        loss: mr_core::Loss::Rounding(&[("cpu", 5), ("gpu", 11)]),
        ..Component::new(
            "An equirectangular camera over the full sphere as the camera data gives it (pose); y is up.",
            mr_core::node_maker(|_| Box::new(Node { camera: Arc::new(aimed(&View::EMPTY)), version: 0 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panoramic camera's footprint grows in proportion to the distance, as its rays part.
    #[test]
    fn its_footprint_is_its_rays_width() {
        camera::footprint_holds(&aimed(&View { eye: [-30.0, 12.0, -40.0], target: [2.5, 0.5, 0.5], ..View::EMPTY }), 100.0);
    }

    #[test]
    fn a_point_of_a_pixel_s_ray_is_seen_at_that_pixel() {
        let cam = aimed(&View { eye: [-30.0, 12.0, -40.0], target: [2.5, 0.5, 0.5], ..View::EMPTY });
        camera::pixel_holds(&cam);
        assert_eq!(cam.pixel([-30.0, 12.0, -40.0], [33, 33]), None);
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn the_middle_looks_at_the_target_the_edges_behind_the_rows_from_up_to_down() {
        let view = View { eye: [1.0, 2.0, 3.0], target: [1.0, 2.0, 9.0], ..View::EMPTY };
        let cam = aimed(&view);
        let screen = [361, 181];
        let r = |x, y| cam.ray([x, y], screen);
        assert!(near(r(180, 90).dir, [0.0, 0.0, 1.0]), "{:?}", r(180, 90));
        assert_eq!(r(180, 90).origin, view.eye);
        // Half a pixel from the edges: behind. A quarter of the width to the left: about a
        // quarter turn left (right is forward x up = -x, so left is +x).
        assert!(r(0, 90).dir[2] < -0.9999 && r(360, 90).dir[2] < -0.9999);
        assert!(r(90, 90).dir[0] > 0.9999, "{:?}", r(90, 90));
        assert!(r(180, 0).dir[1] > 0.9999 && r(180, 180).dir[1] < -0.9999);
        for y in 0..screen[1] {
            for x in (0..screen[0]).step_by(7) {
                let d = r(x, y).dir;
                assert!((d.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
            }
        }
        // Left and right halves mirror each other across the forward-up plane.
        let (a, b) = (r(100, 40).dir, r(260, 40).dir);
        assert!(near([a[0], a[1], a[2]], [-b[0], b[1], b[2]]), "{a:?} {b:?}");
    }
}
