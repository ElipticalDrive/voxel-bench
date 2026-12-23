//! The reference of cameras made of camera data: a pinhole at the eye looking at the target (y up), with
//! the camera data's field of view and lens shift,
//! written for clarity in `f64`, each ray rounded to `f32` last.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Cast, Cone},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

use crate::edges::camera::exact::{Axes, V, aimed, unit};

/// The camera: eye, the three axes of its view and tan(fov / 2).
pub struct Pinhole {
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
    /// Its footprint: no width at the eye, a pixel's height (`2 half / h`) wider per unit of
    /// distance.
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        let (w, h) = (screen[0] as f64, screen[1] as f64);
        let u = ((px[0] as f64 + 0.5) / w * 2.0 - 1.0) * self.half * w / h;
        let v = (1.0 - (px[1] as f64 + 0.5) / h * 2.0 + self.shift) * self.half;
        let dir = unit([0, 1, 2].map(|i| self.forward[i] + u * self.right[i] + v * self.up[i]));
        let ray = Ray { origin: self.eye.map(|x| x as f32), dir: dir.map(|x| x as f32) };
        Cast { ray, cone: Cone { width: 0.0, spread: (2.0 * self.half / h.max(1.0)) as f32 } }
    }
}

pub struct Node {
    camera: Arc<Pinhole>,
}

impl Node {
    fn aimed(p: &View) -> Pinhole {
        let Axes { eye, forward, right, up } = aimed(p.eye, p.target);
        Pinhole { eye, forward, right, up, half: (f64::from(p.fov).to_radians() / 2.0).tan(), shift: f64::from(p.shift) }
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
            self.camera = Arc::new(Node::aimed(io.input::<View>(0)));
        } else {
            camera::give(io, 0, camera(self));
        }
    }
}

fn new(_: &mr_core::Knobs) -> Box<dyn DynNode> {
    Box::new(Node { camera: Arc::new(Node::aimed(&View::EMPTY)) })
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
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
        meta: &[("is", "reference"), ("projection", "pinhole")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference of cameras made of camera data: a pinhole at the eye looking at the target, its field of view and lens shift the camera data's.",
            mr_core::node_maker(new),
        )
    }
}
