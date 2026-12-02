//! The probe of cameras: the ray through every pixel, stored, so two cameras can be compared.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Sample},
    field::{self, Field},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| Sample(cam.ray(px, screen)));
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
        new: |_| Box::new(Node),
        code: vec![("wgsl", WGSL)],
        standing: mr_core::Standing::Probe,
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
