//! A probe of point sets for the checks of components, judging them by the cells they stand in:
//! each point is put in its cell, each side of a cell with no point's cell across it is a face,
//! and the faces are shown as `faces_probe` shows a set: one ray per pixel from outside the box
//! of every cell (where all is empty), at a random point inside it; the nearest face turned
//! towards the ray, and how many points stand in its cell. Order does not show, nor do cells
//! hidden behind others (the edge allows them), but a missing, misplaced or repeated visible
//! cell does. Cells only visible from inside closed cavities are not reached. `seed` chooses
//! the rays.
use std::collections::HashMap;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    faces::{self, Face, Sample},
    field::{self, Field},
    points,
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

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
        let Some(t) = faces::meet(f, o, d) else { continue };
        if best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(f) < faces::tie_key(bf))) {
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
        let points: &points::Value = io.input(0);
        let mut cells: HashMap<[i32; 3], (u16, u32)> = HashMap::new();
        for (cell, material) in points.iter().map(|p| (p.cell(), p.material)) {
            cells.entry(cell).or_insert((material, 0)).1 += 1;
        }
        let mut faces = vec![];
        let mut copies = HashMap::new();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (&cell, &(material, n)) in &cells {
            for a in 0..3 {
                lo[a] = lo[a].min(cell[a] as f32);
                hi[a] = hi[a].max(cell[a] as f32 + 1.0);
            }
            for normal in SIDES {
                if !cells.contains_key(&[0, 1, 2].map(|a| cell[a] + normal[a] as i32)) {
                    faces.push(Face { cell, normal, material });
                    copies.insert((cell, normal), n);
                }
            }
        }
        let faces = &faces;
        if faces.is_empty() {
            (lo, hi) = ([0.0; 3], [1.0; 3]);
        }
        let w = io.extent[0];
        let out = Field::from_fn(io.extent, io.rows, |px| sample(faces, &copies, lo, hi, px[1] * w + px[0], self.seed));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![points::port("points"), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![KnobDecl { name: "seed", default: 1.0, doc: "which rays", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("samples", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "probe")],
        ..Component::new(
            "Samples a point set by rays from outside it: the nearest side of a cell stood in each meets, and the cell's copies.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32 })),
        )
    }
}
