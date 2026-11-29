//! Primary rays: for every pixel, asks a ray query along the camera's ray.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, RayQuery},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Port, Read, Screen, Write};

/// The function per pixel.
fn hit<C: Camera + ?Sized, Q: RayQuery + ?Sized>(cam: &C, query: &Q, px: [u32; 2], screen: Screen, tmax: f32) -> Option<Hit> {
    query.cast(&cam.ray(px, screen), tmax)
}

struct Node {
    tmax: f32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query: &ray_query::Value = io.input(1);
        let out = Field::from_fn(io.screen, |px| hit(&**cam, &**query, px, io.screen, self.tmax));
        io.put::<field::Value<Option<Hit>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "The first hit along the camera's ray through each pixel.",
        inputs: vec![Port::of::<camera::Value>("camera"), Port::of::<ray_query::Value>("query")],
        outputs: vec![Port::of::<field::Value<Option<Hit>>>("hits")],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go" }],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { tmax: k.get("tmax") as f32 }),
    }
}
