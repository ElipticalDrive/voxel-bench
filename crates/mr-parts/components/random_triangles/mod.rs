//! A generator of meshes for the checks of components: each frame `count` random triangles with
//! corners in the box `range` cells each side of the origin, on a grid of 1/64 of a cell (so they
//! are exact in every API, some lie in a cell face's plane and some meet the rays of probes on
//! that grid exactly on an edge), random materials (now and then the largest, 65535). One
//! triangle in eight is flat in an axis plane, one in sixteen degenerate (two corners the
//! same). `seed` chooses all of it; each frame's mesh is new.
use std::sync::Arc;

use crate::edges::triangles::{self, Triangle};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

struct Node {
    seed: u32,
    count: u32,
    range: u32,
    frame: u32,
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

impl Node {
    /// The `i`-th random number of this frame.
    fn random(&self, i: u32) -> u32 {
        hash(hash(hash(self.seed) ^ self.frame.wrapping_mul(0x9e37_79b9)) ^ i)
    }

    fn triangle(&self, k: u32) -> Triangle {
        let r = |j: u32| self.random(16 * k + j);
        let side = 128 * self.range.max(1);
        let point = |j: u32| [0, 1, 2].map(|a| (r(j + a) % side) as f32 * (1.0 / 64.0) - self.range as f32);
        let mut corners = [point(0), point(3), point(6)];
        let pick = r(9);
        if pick.is_multiple_of(8) {
            let a = (pick / 8 % 3) as usize;
            let v = corners[0][a];
            corners.iter_mut().for_each(|c| c[a] = v);
        } else if pick % 16 == 1 {
            corners[2] = corners[1];
        }
        let m = r(10);
        let material = if m.is_multiple_of(16) { u16::MAX } else { 1 + (m >> 4) as u16 % 7 };
        Triangle { corners, material }
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris = (0..self.count).map(|k| self.triangle(k)).collect();
        self.frame += 1;
        io.put::<triangles::Value>(0, Arc::new(tris));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Random meshes, for the checks of components.",
        inputs: vec![],
        outputs: vec![triangles::port("triangles")],
        knobs: vec![
            knob("seed", 1.0, "which sample"),
            knob("count", 24.0, "triangles a frame"),
            knob("range", 8.0, "the box of corners, cells each side of the origin"),
        ],
        functions: vec![FnDecl {
            name: "triangles",
            domain: Domain::Once,
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k: &Knobs| Box::new(Node { seed: k.get("seed") as u32, count: k.get("count").max(0.0) as u32, range: k.get("range").max(1.0) as u32, frame: 0 }),
        code: vec![],
        standing: mr_core::Standing::Generator,
        known: mr_core::known::none,
        cases: Default::default(),
    }
}
