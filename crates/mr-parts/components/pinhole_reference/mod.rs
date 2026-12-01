//! The reference of cameras made of camera data's pose: a pinhole at the eye looking at the target (y up),
//! written for clarity in `f64`, each ray rounded to `f32` last.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Ray, Read, Write};

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V) -> V {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|x| x / l)
}

/// The camera: eye, the three axes of its view and tan(fov / 2).
struct Pinhole {
    eye: V,
    forward: V,
    right: V,
    up: V,
    half: f64,
    shift: f64,
}

impl Camera for Pinhole {
    /// Pixel centres span the image plane at distance 1, `half` high above and below its middle
    /// (moved up by `shift` half-heights), as wide as the frame's aspect says.
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Ray {
        let (w, h) = (screen[0] as f64, screen[1] as f64);
        let u = ((px[0] as f64 + 0.5) / w * 2.0 - 1.0) * self.half * w / h;
        let v = (1.0 - (px[1] as f64 + 0.5) / h * 2.0 + self.shift) * self.half;
        let dir = unit([0, 1, 2].map(|i| self.forward[i] + u * self.right[i] + v * self.up[i]));
        Ray { origin: self.eye.map(|x| x as f32), dir: dir.map(|x| x as f32) }
    }
}

struct Node {
    fov: f64,
    shift: f64,
    camera: Arc<Pinhole>,
}

impl Node {
    fn aimed(&self, p: &View) -> Pinhole {
        let eye = p.eye.map(f64::from);
        let forward = unit(sub(p.target.map(f64::from), eye));
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        Pinhole { eye, forward, right, up: cross(right, forward), half: (self.fov.to_radians() / 2.0).tan(), shift: self.shift }
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.camera = Arc::new(self.aimed(io.input::<View>(0)));
        } else {
            io.put::<camera::Value>(0, self.camera.clone());
        }
    }
}

fn new(k: &Knobs) -> Box<dyn DynNode> {
    let mut n = Node { fov: k.get("fov"), shift: k.get("shift"), camera: Arc::new(Pinhole { eye: [0.0; 3], forward: [0.0; 3], right: [0.0; 3], up: [0.0; 3], half: 0.0, shift: 0.0 }) };
    n.camera = Arc::new(n.aimed(&View::EMPTY));
    Box::new(n)
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Reference of cameras made of camera data's pose: a pinhole at the eye looking at the target.",
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: vec![
            knob("fov", 60.0, "vertical field of view, degrees"),
            knob("shift", 0.0, "lens shift: the image moved up by this many half-heights"),
        ],
        functions: vec![
            FnDecl {
                name: "aim",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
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
                apis: vec!["scalar"],
            },
        ],
        new,
        code: vec![],
        standing: mr_core::Standing::Reference,
        known: known::answers,
    }
}
