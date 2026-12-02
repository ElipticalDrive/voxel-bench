//! The reference of faces seen through a camera: each pixel's camera ray met with every face
//! of the set from its front, up to 1000 along it; the nearest kept; a miss where none is met.
//! Of faces met at equal t (the corner case `tie`, a nearest-wins scatter's): knob `tie` 0 the
//! first by the faces' shared order ([`faces::tie_key`]), 1 the first in the set as given, 2 the
//! last; free mode `any`.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera,
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Orient},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// How a tie is decided: 0 by the shared order, 1 the first given, 2 the last given.
/// The tie knob, and whether its hits hold the orientation.
struct Node(u8, bool);

/// The modes of the knob `tie`.
const TIE: &[mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "ordered" }, mr_core::Mode { value: 1.0, name: "first" }, mr_core::Mode { value: 2.0, name: "last" }];

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.1 { self.run::<ray_query::Orientation>(io) } else { self.run::<()>(io) }
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &faces::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| {
            let ray = cam.ray(px, screen);
            let mut best: Option<(f32, &Face)> = None;
            for f in set.iter() {
                let Some(t) = faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= 1000.0) else { continue };
                let wins = |bf: &Face| match self.0 {
                    0 => faces::tie_key(f) < faces::tie_key(bf),
                    1 => false,
                    _ => true,
                };
                if best.is_none_or(|(bt, bf)| t < bt || (t == bt && wins(bf))) {
                    best = Some((t, f));
                }
            }
            best.map_or(Hit::MISS, |(t, f)| Hit::new(t, f.cell, f.material, || f.normal.map(f32::from)))
        });
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest front face along each pixel's camera ray.",
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits")],
        knobs: vec![mr_core::KnobDecl { name: "tie", default: 0.0, doc: "of faces met at equal t: 0 by the shared order, 1 the first given, 2 the last given", modes: TIE }],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(k.get("tie") as u8, k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: mr_core::Cases { decides: vec![mr_core::Case { knob: "tie", any: Some("any"), made: &[camera::BETWEEN, camera_data::ODD] }], keeps: vec![] },
    }
}
