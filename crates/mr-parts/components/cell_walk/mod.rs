//! The reference query over changes: the non-empty cells kept in (z, y, x) order, each ray
//! through the edge type's shared reference walk (the nearest box along the ray).
mod known;

use std::collections::BTreeMap;

use crate::edges::{
    ray_query::{self, Contact, Hit, Orient, RayQuery},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
struct Cells(Vec<([i32; 3], u16)>, Contact);

impl<O: Orient> RayQuery<O> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        ray_query::nearest_cell_in(&self.0, ray, tmax, self.1)
    }
}

/// The cells, keyed (z, y, x); the contact mode; whether its query's hits hold the orientation.
struct Node(BTreeMap<[i32; 3], u16>, Contact, bool);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let changes: &world_changes::Value = io.input(0);
            for c in changes.iter() {
                let key = [c.cell[2], c.cell[1], c.cell[0]];
                if c.material == 0 {
                    self.0.remove(&key);
                } else {
                    self.0.insert(key, c.material);
                }
            }
        } else {
            let cells = self.0.iter().map(|(k, m)| ([k[2], k[1], k[0]], *m)).collect();
            ray_query::put(io, 0, self.2, Cells(cells, self.1));
        }
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest box of the changed world's cells along the ray.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![ray_query::port("query")],
        knobs: vec![ray_query::contact_knob()],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            FnDecl {
                name: "query",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar"],
            },
        ],
        new: |k| Box::new(Node(BTreeMap::new(), Contact::of(k.get("contact")), k.output_holds(0, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: mr_core::Cases { decides: vec![ray_query::CONTACT_CASE], keeps: vec![] },
    }
}
