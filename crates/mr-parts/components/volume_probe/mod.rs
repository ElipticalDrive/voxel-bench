//! A probe of voxel volumes for the checks of components: one sample per pixel. Pixels 0 and 1
//! hold the bounds' lowest and highest corner (both zero when empty, as every empty box is the
//! same), every other pixel the material of a random cell of the box `range` cells each side
//! of the origin. `seed` chooses the cells.
use std::sync::Arc;

use crate::edges::{
    field::{self, Field},
    voxel_volume::{self, Sample, VoxelVolume},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

fn sample(v: &dyn VoxelVolume, i: u32, seed: u32, range: u32) -> Sample {
    if i < 2 {
        let (lo, hi) = v.bounds();
        let empty = (0..3).any(|a| hi[a] <= lo[a]);
        let cell = if empty { [0; 3] } else if i == 0 { lo } else { hi };
        return Sample { cell, material: 0 };
    }
    let s = hash(seed);
    let cell = [0, 1, 2].map(|a| (hash(s ^ (3 * i + a)) % (2 * range)) as i32 - range as i32);
    Sample { cell, material: v.material(cell) as u32 }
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
    if (i < 2u) {
        let lo = $volume.bounds_min();
        let hi = $volume.bounds_max();
        var c = select(lo, hi, i == 1u);
        if (any(hi <= lo)) { c = vec3<i32>(0); }
        return VolumeSample(c.x, c.y, c.z, 0u);
    }
    let r = u32($knob.range);
    let s = $self.hash(u32($knob.seed));
    let u = vec3<u32>($self.hash(s ^ (3u * i)), $self.hash(s ^ (3u * i + 1u)), $self.hash(s ^ (3u * i + 2u))) % (2u * r);
    let c = vec3<i32>(u) - vec3<i32>(i32(r));
    return VolumeSample(c.x, c.y, c.z, $volume.material(c));
}
";

struct Node {
    seed: u32,
    range: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &voxel_volume::Value = io.input(0);
        let w = io.screen.w;
        let out = Field::from_fn(io.screen, io.rows, |px| sample(&**v, px[1] * w + px[0], self.seed, self.range));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc };
    Component {
        doc: "Samples a voxel volume: its bounds and the materials of random cells.",
        inputs: vec![voxel_volume::port("volume")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![knob("seed", 1.0, "which cells"), knob("range", 12.0, "cells sampled within this many of the origin")],
        functions: vec![FnDecl {
            name: "samples",
            domain: Domain::Screen,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: |k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1) }),
        code: vec![("wgsl", WGSL)],
        role: mr_core::Role::Probe,
    }
}
