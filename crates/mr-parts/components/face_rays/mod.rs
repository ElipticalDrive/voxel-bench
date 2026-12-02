//! The reference of faces seen through a camera: each pixel's camera ray met with every face
//! of the set from its front, up to 1000 along it; the nearest kept, of equal t the first by
//! the faces' shared order; a miss where none is met.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera,
    faces::{self, Face},
    field::{self, Field},
    ray_query::Hit,
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &faces::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| {
            let ray = cam.ray(px, screen);
            let mut best: Option<(f32, &Face)> = None;
            for f in set.iter() {
                let Some(t) = faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= 1000.0) else { continue };
                if best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(f) < faces::tie_key(bf))) {
                    best = Some((t, f));
                }
            }
            best.map_or(Hit::MISS, |(t, f)| Hit { t, cell: f.cell, normal: f.normal, material: f.material })
        });
        io.put::<field::Value<Hit>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest front face along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![field::port::<Hit>("hits")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        standing: mr_core::Standing::Reference,
        known: known::answers,
        cases: Default::default(),
    }
}
