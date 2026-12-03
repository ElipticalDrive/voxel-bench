//! A generator of cameras for the checks of components: each frame a pinhole camera at a random
//! place within `distance` cells of the origin (now and then inside the world), looking at a
//! random point within 4 cells of it, with a field of view of 30 to 90 degrees and, one frame in
//! four, a lens shift. `seed` chooses all of it. With `level` 1 the target is at the eye's height:
//! level cameras only (`camera::level`), tilted as far as `in_plane` allows beyond its default (the
//! room rounding needs). With `between` 1 the eye is on a plane between two layers of cells along x
//! and the target in it (`camera::BETWEEN`).
use std::sync::Arc;

use crate::edges::camera::{self, PINHOLE_WGSL, Pinhole};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Mode, Out, Read, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

pub struct Node {
    seed: u32,
    distance: f32,
    level: bool,
    in_plane: f32,
    between: bool,
    frame: u32,
    camera: Arc<Pinhole>,
}

impl Node {
    fn pose(&self) -> Pinhole {
        let s = hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9));
        let r = |i: u32| (hash(s ^ i) >> 8) as f32 / (1u32 << 24) as f32;
        let (z, phi) = (2.0 * r(0) - 1.0, std::f32::consts::TAU * r(1));
        let ring = (1.0 - z * z).max(0.0).sqrt();
        let far = self.distance * (0.2 + 0.8 * r(2));
        let mut eye = [ring * phi.cos() * far, z * far, ring * phi.sin() * far];
        let mut target = [3, 4, 5].map(|i| 8.0 * r(i) - 4.0);
        if self.level {
            target[1] = eye[1];
        }
        if self.between {
            eye[0] = eye[0].round();
            target[0] = eye[0];
            // Never straight up or down.
            if (target[2] - eye[2]).abs() < 1.0 {
                target[2] = eye[2] + 1.0;
            }
        }
        let shift = if r(6) < 0.25 { 2.0 * r(7) - 1.0 } else { 0.0 };
        let fov = 30.0 + 60.0 * r(8);
        if self.level {
            // A column's rays stray from its plane by less than the sine of the tilt times the
            // height of the view at distance 1, whatever the frame's shape.
            let tilt = (self.in_plane - camera::IN_PLANE).max(0.0) / (2.0 * (fov.to_radians() / 2.0).tan());
            target[1] += (2.0 * r(9) - 1.0) * tilt * (target[0] - eye[0]).hypot(target[2] - eye[2]);
        }
        Pinhole::looking(eye, target, fov, shift)
    }
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Pinhole> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.camera = Arc::new(self.pose());
            self.frame += 1;
        } else {
            camera::give(io, 0, camera(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.frame as u64
    }
    /// The camera, then the frame (which the code does not read).
    fn words(&self) -> Vec<Vec<u32>> {
        let mut words = self.camera.words();
        words.push(self.frame);
        vec![words]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let mut words = words.into_iter().next().expect("the camera's binding");
        self.frame = words.pop().expect("the frame");
        self.camera = Arc::new(Pinhole::of_words(&words));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Random pinhole cameras around the origin, a new one each frame.",
        inputs: vec![],
        outputs: vec![camera::port("camera").within(camera::level("in_plane"), &[("level", 1.0)]).within(camera::BETWEEN, &[("between", 1.0)])],
        knobs: vec![knob("seed", 1.0, "which cameras"), knob("distance", 30.0, "eyes within this many cells of the origin"),
            KnobDecl { name: "level", default: 0.0, doc: "1: level cameras only (target at the eye's height)", modes: &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "level" }] },
            knob("in_plane", camera::IN_PLANE as f64, "with level 1: how far a ray may stray from the vertical plane of its screen column (camera::level); what it has beyond its default is tilt"),
            KnobDecl { name: "between", default: 0.0, doc: "1: eye and target in a plane between two layers of cells along x", modes: &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "between" }] },
        ],
        functions: vec![
            FnDecl {
                name: "move",
                domain: Domain::Once,
                reads: vec![Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            FnDecl {
                name: "camera",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
            },
        ],
        new: mr_core::node_maker(|k| {
            let mut n = Node { seed: k.get("seed") as u32, distance: k.get("distance") as f32, level: k.get("level") >= 0.5, in_plane: k.get("in_plane") as f32, between: k.get("between") >= 0.5, frame: 0, camera: Arc::new(Pinhole::looking([1.0; 3], [0.0; 3], 60.0, 0.0)) };
            n.camera = Arc::new(n.pose());
            Box::new(n)
        }),
        code: vec![("wgsl", PINHOLE_WGSL), ("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "generator")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
