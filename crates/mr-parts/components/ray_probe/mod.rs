//! The probe of cameras: the ray through every pixel, stored, so two cameras can be compared.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera, Sample},
    field::{self, Field},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node;

/// The ray through pixel `px`, for scalar code built together (the camera compiled in where the
/// build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn rays<C: Camera + ?Sized>(_: &Node, px: [u32; 2], extent: [u32; 2], cam: &C) -> Sample {
    Sample(cam.ray(px, extent))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| rays(self, px, screen, &**cam));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

const WGSL: &str = "
fn $self.rays(px: vec2<u32>, screen: vec2<u32>) -> RaySample {
    let r = $camera.ray(px, screen);
    return RaySample(r.origin.x, r.origin.y, r.origin.z, r.dir.x, r.dir.y, r.dir.z);
}
";

pub fn component() -> Component {
    Component {
        doc: "Probe of cameras: the ray through every pixel.",
        inputs: vec![camera::port("camera"), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("rays")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "rays",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|_| Box::new(Node)),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{rays}"))],
        meta: &[("is", "probe")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
