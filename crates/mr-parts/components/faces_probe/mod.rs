//! A probe of face sets for the checks of components, judging them by what they show: one ray
//! per pixel from outside the box of every face's cell (where all is empty), at a random point
//! inside it; the nearest face turned towards the ray, and how many times the set holds it.
//! Order does not show, nor do faces hidden behind others (the edge allows them), but a
//! missing, misplaced or repeated visible face does. Faces only visible from inside closed
//! cavities are not reached. `seed` chooses the rays.
use std::collections::HashMap;
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face, Sample},
    field::{self, Field},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// A float in [0, 1) from `x`.
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// Where the ray meets `f` from its front, if it does: t >= 0.
fn meet(f: &Face, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
    let a = f.axis();
    let s = f.normal[a] as f32;
    if d[a] * s >= 0.0 {
        return None;
    }
    let plane = f.cell[a] as f32 + if s > 0.0 { 1.0 } else { 0.0 };
    let t = (plane - o[a]) / d[a];
    if t < 0.0 {
        return None;
    }
    let inside = (0..3).filter(|&b| b != a).all(|b| {
        let p = o[b] + t * d[b];
        p >= f.cell[b] as f32 && p <= f.cell[b] as f32 + 1.0
    });
    inside.then_some(t)
}

/// Orders faces of equal t: by cell (z, y, x), then normal.
fn key(f: &Face) -> ([i32; 3], [i8; 3]) {
    ([f.cell[2], f.cell[1], f.cell[0]], f.normal)
}

fn sample(faces: &[Face], copies: &HashMap<([i32; 3], [i8; 3]), u32>, lo: [f32; 3], hi: [f32; 3], i: u32, seed: u32) -> Sample {
    let s = hash(seed);
    let r = |k: u32| unit(hash(s ^ (6 * i + k)));
    let centre: [f32; 3] = [0, 1, 2].map(|a| (lo[a] + hi[a]) / 2.0);
    let radius = (0..3).map(|a| (hi[a] - lo[a]).powi(2)).sum::<f32>().sqrt() / 2.0 + 1.0;
    // A direction uniform on the sphere, the origin that far out from the centre.
    let (z, phi) = (2.0 * r(0) - 1.0, std::f32::consts::TAU * r(1));
    let ring = (1.0 - z * z).max(0.0).sqrt();
    let out = [ring * phi.cos(), ring * phi.sin(), z];
    let o: [f32; 3] = [0, 1, 2].map(|a| centre[a] + radius * out[a]);
    let target: [f32; 3] = [0, 1, 2].map(|a| lo[a] + (hi[a] - lo[a]) * r(2 + a as u32));
    let d: [f32; 3] = [0, 1, 2].map(|a| target[a] - o[a]);
    let mut best: Option<(f32, &Face)> = None;
    for f in faces {
        let Some(t) = meet(f, o, d) else { continue };
        if best.is_none_or(|(bt, bf)| t < bt || (t == bt && key(f) < key(bf))) {
            best = Some((t, f));
        }
    }
    match best {
        Some((t, f)) => Sample { t, cell: f.cell, normal: f.normal, material: f.material as u32, copies: copies[&(f.cell, f.normal)] },
        None => Sample::default(),
    }
}

struct Node {
    seed: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let faces: &faces::Value = io.input(0);
        let mut copies = HashMap::new();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for f in faces.iter() {
            *copies.entry((f.cell, f.normal)).or_insert(0) += 1;
            for a in 0..3 {
                lo[a] = lo[a].min(f.cell[a] as f32);
                hi[a] = hi[a].max(f.cell[a] as f32 + 1.0);
            }
        }
        if faces.is_empty() {
            (lo, hi) = ([0.0; 3], [1.0; 3]);
        }
        let w = io.screen.w;
        let out = Field::from_fn(io.screen, io.rows, |px| sample(faces, &copies, lo, hi, px[1] * w + px[0], self.seed));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Samples a face set by rays from outside it: the nearest face each meets, and its copies.",
        inputs: vec![faces::port("faces")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which rays" }],
        functions: vec![FnDecl {
            name: "samples",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { seed: k.get("seed") as u32 }),
        code: vec![],
        role: mr_core::Role::Probe,
    }
}
