//! The reference of orthographic cameras made of camera data: parallel rays along the direction
//! from the eye to the target (y up), each from the point of the plane through the eye across it
//! that its pixel's centre takes in a view `extent` cells high (a knob), as wide as the frame's
//! aspect says, moved up by the lens shift in half-heights; written for clarity in `f64`, each
//! ray rounded to `f32` last.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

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

/// The camera: eye, the three axes of its view, half the view's height and the shift.
pub struct Orthographic {
    eye: V,
    forward: V,
    right: V,
    up: V,
    half: f64,
    shift: f64,
}

impl Camera for Orthographic {
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Ray {
        let (w, h) = (screen[0] as f64, screen[1] as f64);
        let u = ((px[0] as f64 + 0.5) / w * 2.0 - 1.0) * self.half * w / h;
        let v = (1.0 - (px[1] as f64 + 0.5) / h * 2.0 + self.shift) * self.half;
        let origin = [0, 1, 2].map(|i| self.eye[i] + u * self.right[i] + v * self.up[i]);
        Ray { origin: origin.map(|x| x as f32), dir: self.forward.map(|x| x as f32) }
    }
}

pub struct Node {
    extent: f64,
    camera: Arc<Orthographic>,
}

impl Node {
    fn aimed(&self, p: &View) -> Orthographic {
        let eye = p.eye.map(f64::from);
        let forward = unit(sub(p.target.map(f64::from), eye));
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        Orthographic { eye, forward, right, up: cross(right, forward), half: self.extent / 2.0, shift: f64::from(p.shift) }
    }
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Orthographic> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.camera = Arc::new(self.aimed(io.input::<View>(0)));
        } else {
            camera::give(io, 0, camera(self));
        }
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: vec![KnobDecl { name: "extent", default: 32.0, doc: "the view's height in cells", ..Default::default() }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("aim", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("camera", Domain::Open)
            },
        ],
        code: vec![("scalar", concat!(module_path!(), "::{camera}"))],
        meta: &[("is", "reference"), ("projection", "orthographic")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference of orthographic cameras made of camera data: parallel rays toward the target from a view `extent` high, its lens shift the camera data's.",
            mr_core::node_maker(|k| {
                let mut n = Node { extent: k.get("extent"), camera: Arc::new(Orthographic { eye: [0.0; 3], forward: [0.0; 3], right: [0.0; 3], up: [0.0; 3], half: 0.0, shift: 0.0 }) };
                n.camera = Arc::new(n.aimed(&View::EMPTY));
                Box::new(n)
            }),
        )
    }
}
