//! A reference walk: tests the ray against every non-empty cell's box and keeps the nearest
//! (the edge type's shared reference walk).
mod known;

use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Contact, Hit, RayQuery},
    voxel_volume,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
struct Cells(Vec<([i32; 3], u16)>, Contact);

impl RayQuery for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
        ray_query::nearest_cell_in(&self.0, ray, tmax, self.1)
    }
}

struct Node(Contact);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        let (lo, hi) = volume.bounds();
        let mut cells = vec![];
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    let m = volume.material([x, y, z]);
                    if m != 0 {
                        cells.push(([x, y, z], m));
                    }
                }
            }
        }
        io.put::<ray_query::Value>(0, Arc::new(Cells(cells, self.0)));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest of every non-empty cell's box along the ray.",
        inputs: vec![voxel_volume::port("volume")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![ray_query::contact_knob()],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(Contact::of(k.get("contact")))),
        code: vec![],
        standing: mr_core::Standing::Reference,
        known: known::answers,
        cases: mr_core::Cases { decides: vec![ray_query::CONTACT_CASE], keeps: vec![] },
    }
}
