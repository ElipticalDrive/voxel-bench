//! The reference of orthographic cameras made of camera data: parallel rays along the direction
//! from the eye to the target (y up), each from the point of the plane through the eye across it
//! that its pixel's centre takes in a view `extent` cells high (a knob), as wide as the frame's
//! aspect says, moved up by the lens shift in half-heights; written for clarity in `f64`, each
//! ray rounded to `f32` last.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Cast, Cone},
    camera_data::{self, View},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Vec3, Write};

use crate::edges::camera::exact::{Axes, V, aimed, dot, sub};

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
    /// Its footprint: a pixel's height wide (`2 half / h`), spreading not at all.
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> Cast {
        let (w, h) = (screen[0] as f64, screen[1] as f64);
        let u = ((px[0] as f64 + 0.5) / w * 2.0 - 1.0) * self.half * w / h;
        let v = (1.0 - (px[1] as f64 + 0.5) / h * 2.0 + self.shift) * self.half;
        let origin = [0, 1, 2].map(|i| self.eye[i] + u * self.right[i] + v * self.up[i]);
        let ray = Ray { origin: origin.map(|x| x as f32), dir: self.forward.map(|x| x as f32) };
        Cast { ray, cone: Cone { width: (2.0 * self.half / h.max(1.0)) as f32, spread: 0.0 } }
    }
    /// The inverse of `ray`; nothing behind the plane through the eye.
    fn pixel(&self, p: Vec3, screen: [u32; 2]) -> Option<[f32; 2]> {
        let (w, h) = (screen[0] as f64, screen[1] as f64);
        let d = sub(p.map(f64::from), self.eye);
        if dot(d, self.forward) < 0.0 {
            return None;
        }
        let x = (dot(d, self.right) / (self.half * w / h) + 1.0) / 2.0 * w - 0.5;
        let y = (1.0 + self.shift - dot(d, self.up) / self.half) / 2.0 * h - 0.5;
        Some([x as f32, y as f32])
    }
}

pub struct Node {
    extent: f64,
    camera: Arc<Orthographic>,
}

impl Node {
    fn aimed(&self, p: &View) -> Orthographic {
        let Axes { eye, forward, right, up } = aimed(p.eye, p.target);
        Orthographic { eye, forward, right, up, half: self.extent / 2.0, shift: f64::from(p.shift) }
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

pub type Is<'s> = crate::nodes::view_camera::ViewCamera<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![camera::port("camera")],
        knobs: crate::edges::camera::knobs::EXTENT.to_vec(),
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("aim", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_a_pixel_s_ray_is_seen_at_that_pixel() {
        let view = View { eye: [-30.0, 12.0, -40.0], target: [2.5, 0.5, 0.5], shift: 0.25, ..View::EMPTY };
        let cam = Node { extent: 20.0, camera: Arc::new(Orthographic { eye: [0.0; 3], forward: [0.0; 3], right: [0.0; 3], up: [0.0; 3], half: 0.0, shift: 0.0 }) }.aimed(&view);
        camera::pixel_holds(&cam);
        assert_eq!(cam.pixel([-62.5, 23.5, -80.5], [33, 33]), None);
    }
}
