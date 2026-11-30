//! A reference walk: tests the ray against every non-empty cell's box and keeps the nearest.
//! Slow by design and simple enough to trust.
use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Hit, RayQuery},
    voxel_volume,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

struct Cells(Vec<([i32; 3], u16)>);

impl RayQuery for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for &(cell, material) in &self.0 {
            let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
            let mut miss = false;
            for a in 0..3 {
                let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
                if d == 0.0 {
                    miss |= o < lo || o >= lo + 1.0;
                    continue;
                }
                let (ta, tb) = ((lo - o) / d, (lo + 1.0 - o) / d);
                let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
                if near > t0 {
                    (t0, axis) = (near, Some(a));
                }
                t1 = t1.min(far);
            }
            if miss || t0 > t1 || best.is_some_and(|b| b.t <= t0) {
                continue;
            }
            let mut normal = [0i8; 3];
            if let Some(a) = axis {
                normal[a] = if ray.dir[a] > 0.0 { -1 } else { 1 };
            }
            best = Some(Hit { t: t0, cell, normal, material });
        }
        best
    }
}

struct Node;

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
        io.put::<ray_query::Value>(0, Arc::new(Cells(cells)));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference: the nearest of every non-empty cell's box along the ray.",
        inputs: vec![voxel_volume::port("volume")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |_| Box::new(Node),
        code: vec![],
        role: mr_core::Role::Reference,
    }
}
