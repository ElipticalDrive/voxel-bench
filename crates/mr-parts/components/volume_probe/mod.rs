//! A probe of voxel volumes for the checks of components: one sample per pixel, a random cell
//! of the box `range` cells each side of the origin: its material, and whether it is non-empty
//! but outside the bounds (the bounds may be any box holding every non-empty cell, so only a
//! breach of that shows). `seed` chooses the cells.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    voxel_volume::{self, Sample, VoxelVolume},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

fn sample<T: VoxelVolume + ?Sized>(v: &T, i: u32, seed: u32, range: u32) -> Sample {
    let s = hash(seed);
    let cell = [0, 1, 2].map(|a| (hash(s ^ (3 * i + a)) % (2 * range)) as i32 - range as i32);
    let material = v.material(cell) as u32;
    let (lo, hi) = v.bounds();
    let outside = (0..3).any(|a| cell[a] < lo[a] || cell[a] >= hi[a]);
    Sample { cell, material, stray: (material != 0 && outside) as u32 }
}

const WGSL: &str = "
fn $self.hash(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> VolumeSample {
    let i = px.y * screen.x + px.x;
    let r = u32($knob.range);
    let s = $self.hash(u32($knob.seed));
    let u = vec3<u32>($self.hash(s ^ (3u * i)), $self.hash(s ^ (3u * i + 1u)), $self.hash(s ^ (3u * i + 2u))) % (2u * r);
    let c = vec3<i32>(u) - vec3<i32>(i32(r));
    let m = $volume.material(c);
    let outside = any(c < $volume.bounds_min()) || any(c >= $volume.bounds_max());
    return VolumeSample(c.x, c.y, c.z, m, select(0u, 1u, m != 0u && outside));
}
";

pub struct Node {
    seed: u32,
    range: u32,
}

/// The sample at pixel `px`, for scalar code built together (the volume compiled in where the
/// build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn samples<T: VoxelVolume + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    v: &T,
) -> Sample {
    sample(v, px[1] * extent[0] + px[0], node.seed, node.range)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &voxel_volume::Value = io.input(0);
        let extent = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| samples(self, px, extent, &**v));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, modes: &[] };
    Component {
        doc: "Samples a voxel volume: the materials of random cells, and any outside its bounds.",
        inputs: vec![voxel_volume::port("volume"), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![knob("seed", 1.0, "which cells"), knob("range", 12.0, "cells sampled within this many of the origin")],
        functions: vec![FnDecl {
            name: "samples",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1) })),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{samples}"))],
        meta: &[("is", "probe")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
