//! Primary rays: for every pixel, asks a ray query along the camera's ray.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The function per pixel.
#[inline]
fn hit<C: Camera + ?Sized, Q: RayQuery + ?Sized>(cam: &C, query: &Q, px: [u32; 2], screen: [u32; 2], tmax: f32) -> Hit {
    query.cast(&cam.ray(px, screen), tmax).unwrap_or(Hit::MISS)
}

const WGSL: &str = "
fn $self.hits(px: vec2<u32>, screen: vec2<u32>) -> Hit {
    return $query.cast($camera.ray(px, screen), f32($knob.tmax));
}
";

pub struct Node {
    tmax: f32,
}

/// `hits` per pixel, for scalar code built together.
#[inline]
pub fn hits(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &camera::Value, query: &ray_query::Value) -> Hit {
    hit(&**cam, &**query, px, extent, node.tmax)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query: &ray_query::Value = io.input(1);
        let out = Field::from_fn(io.extent, io.rows, |px| hit(&**cam, &**query, px, io.extent, self.tmax));
        io.put::<field::Value<Hit>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "The first hit along the camera's ray through each pixel.",
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::port::<Hit>("hits")],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", modes: &[] }],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k| Box::new(Node { tmax: k.get("tmax") as f32 }),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{hits}"))],
        standing: mr_core::Standing::Technique,
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
