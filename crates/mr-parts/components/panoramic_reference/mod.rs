//! The reference of panoramic cameras made of camera data: from the eye, the ray through each
//! pixel's centre on the equirectangular map of the full sphere, its middle toward the target
//! (y up): longitude -180 to 180 degrees left to right, latitude 90 to -90 top to bottom, a
//! longitude turning toward the camera's right (forward x up); written for clarity in `f64`,
//! each ray rounded to `f32` last.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Cast, Cone},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

use crate::edges::camera::exact::{self, Axes, V, unit};

/// The camera: eye and the three axes of its view.
pub struct Panoramic {
    eye: V,
    forward: V,
    right: V,
    up: V,
}

impl Camera for Panoramic {
    /// Its footprint: no width at the eye, a pixel's height of latitude (`pi / h`) wider per
    /// unit of distance.
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        let pi = std::f64::consts::PI;
        let lon = ((px[0] as f64 + 0.5) / screen[0] as f64 * 2.0 - 1.0) * pi;
        let lat = (0.5 - (px[1] as f64 + 0.5) / screen[1] as f64) * pi;
        let d = [0, 1, 2].map(|i| lat.cos() * (lon.cos() * self.forward[i] + lon.sin() * self.right[i]) + lat.sin() * self.up[i]);
        let ray = Ray { origin: self.eye.map(|x| x as f32), dir: unit(d).map(|x| x as f32) };
        Cast { ray, cone: Cone { width: 0.0, spread: (pi / f64::from(screen[1].max(1))) as f32 } }
    }
}

fn aimed(p: &View) -> Panoramic {
    let Axes { eye, forward, right, up } = exact::aimed(p.eye, p.target);
    Panoramic { eye, forward, right, up }
}

pub struct Node {
    camera: Arc<Panoramic>,
}

/// Its camera, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn camera(node: &Node) -> Arc<Panoramic> {
    node.camera.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.camera = Arc::new(aimed(io.input::<View>(0)));
        } else {
            camera::give(io, 0, camera(self));
        }
    }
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
        meta: &[("is", "reference"), ("projection", "panoramic")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference of panoramic cameras made of camera data: equirectangular rays over the full sphere from the eye, the middle toward the target.",
            mr_core::node_maker(|_| Box::new(Node { camera: Arc::new(aimed(&View::EMPTY)) })),
        )
    }
}
